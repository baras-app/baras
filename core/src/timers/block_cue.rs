//! A priority block's own audio: its bars are silent, the block cues for them
//!
//! The block counts down to its turn (its soonest bar) with the global block countdown and plays
//! the global block sound at the turn. It only speaks when one of its bars has audio on, in the
//! voice of the soonest of those. It cues once per turn: a cast from the pool or the turn slipping
//! well past the one cued arms it again; a turn too close for the countdown still gets its sound.

use std::collections::HashMap;

use chrono::{Duration, NaiveDateTime};

use super::active::{countdown_due, secs_until};
use super::countdown_turn::CountdownOwner;
use super::{ActiveTimer, FiredAlert, TimerKey, TimerManager};

/// A turn later than the one cued by more than two boss GCDs is a new turn, not a slip
const SLIP_MS: i64 = (2.0 * baras_types::BOSS_GCD_SECS * 1000.0) as i64;
/// A turn later than the one cued by more than half a boss GCD is the pool's next turn
const NEW_TURN_MS: i64 = (0.5 * baras_types::BOSS_GCD_SECS * 1000.0) as i64;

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

    pub(super) fn is_block(&self, id: u8) -> bool {
        self.id == id
    }

    /// Stay quiet for the rest of this turn's countdown
    pub(super) fn skip_countdown(&mut self) {
        self.countdown_announced = [true; 10];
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
    /// The soonest bar with audio on; a block without one is silent
    voice: Option<(NaiveDateTime, &'a str)>,
}

fn block_audio(timers: &HashMap<TimerKey, ActiveTimer>, id: u8) -> Option<BlockAudio<'_>> {
    let mut audio: Option<BlockAudio> = None;
    // a bar hidden for the player's role never sets the turn or speaks for it
    for (key, t) in timers
        .iter()
        .filter(|(_, t)| t.block == id && !t.is_dropped() && !t.role_hidden)
    {
        let a = audio.get_or_insert(BlockAudio {
            turn: t.shown_end(),
            key,
            voice: None,
        });
        if t.shown_end() < a.turn {
            a.turn = t.shown_end();
            a.key = key;
        }
        if t.audio_enabled && a.voice.is_none_or(|(end, _)| t.shown_end() < end) {
            a.voice = Some((t.shown_end(), &t.countdown_voice));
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
            if !cue.rearm {
                continue;
            }
            let secs = secs_until(audio.turn, now);
            if secs > self.display.block_countdown as f32 {
                cue.arm();
            } else if secs > 0.0
                && cue
                    .cued_turn
                    .is_some_and(|t| audio.turn - t > Duration::milliseconds(NEW_TURN_MS))
            {
                // the pool's next turn is too close for a full countdown: its sound still plays
                cue.arm();
                cue.skip_countdown();
            }
        }
    }

    /// A bar of block `id` was cast just before the block's turn, or reached its zero at `now`:
    /// whether the block's sound is still owed, which plays it now
    pub(super) fn take_block_sound(&mut self, id: u8, cast_bar_audio: bool, now: NaiveDateTime) -> bool {
        let voiced = cast_bar_audio || block_audio(&self.active_timers, id).is_some_and(|a| a.voice.is_some());
        let Some(cue) = self.block_cues.iter_mut().find(|c| c.id == id) else {
            return false;
        };
        let owed = voiced && !cue.sound_fired;
        cue.sound_fired |= owed;
        if owed {
            cue.cued_turn.get_or_insert(now);
        }
        owed
    }

    /// The blocks' countdown numbers due at `now`: the block, its turn, and (name, seconds, voice)
    pub(super) fn block_countdowns(
        &mut self,
        now: NaiveDateTime,
    ) -> Vec<(CountdownOwner, NaiveDateTime, (String, u8, String))> {
        let mut out = Vec::new();
        for cue in &mut self.block_cues {
            let Some(audio) = block_audio(&self.active_timers, cue.id) else {
                continue;
            };
            let Some((_, voice)) = audio.voice else {
                continue;
            };
            let remaining = secs_until(audio.turn, now);
            if let Some(secs) = countdown_due(&mut cue.countdown_announced, self.display.block_countdown, remaining) {
                cue.cued_turn.get_or_insert(audio.turn);
                out.push((
                    CountdownOwner::Block(cue.id),
                    audio.turn,
                    (self.active_timers[audio.key].name.clone(), secs, voice.to_string()),
                ));
            }
        }
        out
    }

    /// The blocks' sounds due at `now`: the global block sound, at the turn
    pub(super) fn block_sounds(&mut self, now: NaiveDateTime) -> Vec<FiredAlert> {
        let mut out = Vec::new();
        for cue in &mut self.block_cues {
            let Some(audio) = block_audio(&self.active_timers, cue.id) else {
                continue;
            };
            if audio.voice.is_none() || cue.sound_fired || secs_until(audio.turn, now) > 0.0 {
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
