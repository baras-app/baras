//! A priority block's own audio: its bars are silent, the block cues for them
//!
//! The block counts down to its turn (its soonest bar) with the longest countdown among its bars,
//! in that bar's voice, and plays the global block sound at the longest audio offset among them
//! (at the turn without one). Only bars with audio on count. It cues once per turn: a cast from the
//! pool or the turn slipping well past the one cued arms it again, once a full cue fits.

use std::collections::HashMap;

use chrono::{Duration, NaiveDateTime};

use super::active::{countdown_due, secs_until};
use super::{ActiveTimer, FiredAlert, TimerKey, TimerManager};

/// A turn later than the one cued by more than two boss GCDs is a new turn, not a slip
const SLIP_MS: i64 = (2.0 * baras_types::BOSS_GCD_SECS * 1000.0) as i64;

#[derive(Debug, Clone)]
pub(super) struct BlockCue {
    id: u8,
    /// The turn a cue played for; `None` until one does
    cued_turn: Option<NaiveDateTime>,
    /// A pool cast or a long slip asked for a new cue: it arms once a full one fits
    rearm: bool,
    countdown_announced: [bool; 10],
    sound_fired: bool,
}

impl BlockCue {
    /// A new block carries on from what its bars already played on their own
    fn new(id: u8, timers: &HashMap<TimerKey, ActiveTimer>) -> Self {
        let mut cue = Self {
            id,
            cued_turn: None,
            rearm: false,
            countdown_announced: [false; 10],
            sound_fired: false,
        };
        for t in timers.values().filter(|t| t.block == id) {
            for (block, bar) in cue.countdown_announced.iter_mut().zip(t.countdown_announced) {
                *block |= bar;
            }
            cue.sound_fired |= t.audio_offset_fired || t.shown_expiry_fired;
        }
        cue
    }

    fn arm(&mut self) {
        self.cued_turn = None;
        self.rearm = false;
        self.countdown_announced = [false; 10];
        self.sound_fired = false;
    }
}

/// What a block's bars ask of it
struct BlockAudio<'a> {
    /// The soonest bar: the block's turn
    turn: NaiveDateTime,
    key: &'a TimerKey,
    countdown_start: u8,
    voice: &'a str,
    offset: u8,
    /// Any bar with audio on
    sound: bool,
}

impl BlockAudio<'_> {
    /// Seconds before the turn its first cue plays
    fn lead(&self) -> f32 {
        self.countdown_start.max(self.offset) as f32
    }
}

fn block_audio(timers: &HashMap<TimerKey, ActiveTimer>, id: u8) -> Option<BlockAudio<'_>> {
    let mut audio: Option<BlockAudio> = None;
    for (key, t) in timers.iter().filter(|(_, t)| t.block == id && !t.is_dropped()) {
        let a = audio.get_or_insert(BlockAudio {
            turn: t.shown_end(),
            key,
            countdown_start: 0,
            voice: &t.countdown_voice,
            offset: 0,
            sound: false,
        });
        if t.shown_end() < a.turn {
            a.turn = t.shown_end();
            a.key = key;
        }
        if !t.audio_enabled || t.role_hidden {
            continue;
        }
        a.sound = true;
        a.offset = a.offset.max(t.audio_offset);
        if t.countdown_start > a.countdown_start {
            a.countdown_start = t.countdown_start;
            a.voice = &t.countdown_voice;
        }
    }
    audio
}

impl TimerManager {
    /// A bar of block `id` was cast: the pool's next turn cues again
    pub(super) fn rearm_block(&mut self, id: u8) {
        if let Some(cue) = self.block_cues.iter_mut().find(|c| c.id == id) {
            cue.rearm = true;
        }
    }

    /// Follow the blocks on show (after `latch_blocks`), arming a cue that asked for it once a full one fits
    pub(super) fn sync_block_cues(&mut self, now: NaiveDateTime) {
        let blocks = &self.blocks;
        self.block_cues.retain(|c| blocks.contains(&c.id));
        for &id in &self.blocks {
            if !self.block_cues.iter().any(|c| c.id == id) {
                self.block_cues.push(BlockCue::new(id, &self.active_timers));
            }
        }
        for cue in &mut self.block_cues {
            let Some(audio) = block_audio(&self.active_timers, cue.id) else {
                continue;
            };
            if cue
                .cued_turn
                .is_some_and(|t| audio.turn - t > Duration::milliseconds(SLIP_MS))
            {
                cue.rearm = true;
            }
            if cue.rearm && secs_until(audio.turn, now) > audio.lead() {
                cue.arm();
            }
        }
    }

    /// The blocks' countdown numbers due at `now`, as (name, seconds, voice)
    pub(super) fn block_countdowns(&mut self, now: NaiveDateTime) -> Vec<(String, u8, String)> {
        let mut out = Vec::new();
        for cue in &mut self.block_cues {
            let Some(audio) = block_audio(&self.active_timers, cue.id) else {
                continue;
            };
            let remaining = secs_until(audio.turn, now);
            if let Some(secs) = countdown_due(&mut cue.countdown_announced, audio.countdown_start, remaining) {
                cue.cued_turn.get_or_insert(audio.turn);
                out.push((
                    self.active_timers[audio.key].name.clone(),
                    secs,
                    audio.voice.to_string(),
                ));
            }
        }
        out
    }

    /// The blocks' sounds due at `now`: the global block sound at the longest offset, or at the turn
    pub(super) fn block_sounds(&mut self, now: NaiveDateTime) -> Vec<FiredAlert> {
        let mut out = Vec::new();
        for cue in &mut self.block_cues {
            let Some(audio) = block_audio(&self.active_timers, cue.id) else {
                continue;
            };
            if !audio.sound || cue.sound_fired || secs_until(audio.turn, now) > audio.offset as f32 {
                continue;
            }
            cue.sound_fired = true;
            cue.cued_turn.get_or_insert(audio.turn);
            let bar = &self.active_timers[audio.key];
            out.push(FiredAlert {
                id: bar.definition_id.clone(),
                name: bar.name.clone(),
                text: String::new(),
                color: Some(bar.color),
                timestamp: now,
                alert_text_enabled: false,
                audio_enabled: true,
                audio_file: Some(self.display.block_sound.clone()),
                icon_ability_id: bar.icon_ability_id,
                remaining_secs: None,
            });
        }
        out
    }
}
