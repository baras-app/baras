//! A priority block's bars are silent; the block cues for them in the voice of its soonest bar with audio on. It cues
//! once per turn: a pool cast or the turn slipping well past the one cued arms it again; a turn too close for the
//! countdown still gets its sound.

use std::collections::HashMap;

use chrono::{Duration, NaiveDateTime};

use super::countdown_turn::CountdownOwner;
use super::cues::SpokenNumber;
use crate::cue::{CueState, FiredAlert};
use crate::timers::active::secs_until;
use crate::timers::{ActiveTimer, TimerKey, TimerManager};

const SLIP_MS: i64 = (2.0 * baras_types::BOSS_GCD_SECS * 1000.0) as i64;
const NEW_TURN_MS: i64 = (0.5 * baras_types::BOSS_GCD_SECS * 1000.0) as i64;

#[derive(Debug, Clone)]
pub(in crate::timers) struct BlockCue {
    id: u8,
    /// `None` until one plays
    cued_turn: Option<NaiveDateTime>,
    rearm: bool,
    said: CueState,
}

impl BlockCue {
    /// A new block carries on from what its bars already played on their own
    fn new(id: u8, timers: &HashMap<TimerKey, ActiveTimer>) -> Self {
        let mut cue = Self {
            id,
            cued_turn: None,
            rearm: false,
            said: CueState::default(),
        };
        for t in timers.values().filter(|t| t.block == id) {
            cue.said.absorb(&t.cue);
            cue.said.sound_fired |= t.shown_expiry_fired;
        }
        cue
    }

    pub(in crate::timers) fn is_block(&self, id: u8) -> bool {
        self.id == id
    }

    pub(in crate::timers) fn skip_countdown(&mut self) {
        self.said.skip_countdown();
    }

    fn arm(&mut self) {
        self.cued_turn = None;
        self.rearm = false;
        self.said = CueState::default();
    }
}

struct BlockAudio<'a> {
    turn: NaiveDateTime,
    key: &'a TimerKey,
    /// A block without one is silent
    voice: Option<&'a str>,
}

fn block_audio(timers: &HashMap<TimerKey, ActiveTimer>, id: u8) -> Option<BlockAudio<'_>> {
    // a bar hidden for the player's role never sets the turn or speaks for it
    let bars = || {
        timers
            .iter()
            .filter(|(_, t)| t.block == id && !t.is_dropped() && !t.role_hidden)
    };
    // Equal ends go by id: the map's own order changes from run to run
    let first = |a: &(&TimerKey, &ActiveTimer), b: &(&TimerKey, &ActiveTimer)| {
        (a.1.shown_end(), &a.0.definition_id).cmp(&(b.1.shown_end(), &b.0.definition_id))
    };
    let (key, soonest) = bars().min_by(first)?;
    let voice = bars().filter(|(_, t)| t.look.audio_enabled).min_by(first);
    Some(BlockAudio {
        turn: soonest.shown_end(),
        key,
        voice: voice.map(|(_, t)| t.voice()),
    })
}

impl TimerManager {
    pub(in crate::timers) fn rearm_block(&mut self, id: u8) {
        if let Some(cue) = self.run.block_cues.iter_mut().find(|c| c.id == id) {
            cue.rearm = true;
        }
    }

    /// After `latch_blocks`
    pub(in crate::timers) fn sync_block_cues(&mut self, now: NaiveDateTime) {
        let blocks = &self.run.blocks;
        self.run.block_cues.retain(|c| blocks.contains(&c.id));
        for &id in &self.run.blocks {
            if !self.run.block_cues.iter().any(|c| c.id == id) {
                self.run.block_cues.push(BlockCue::new(id, &self.run.active_timers));
            }
        }
        for cue in &mut self.run.block_cues {
            let Some(audio) = block_audio(&self.run.active_timers, cue.id) else {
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

    /// Cast just before the block's turn, or reached its zero at `now`: whether the block's sound is still owed
    pub(in crate::timers) fn take_block_sound(&mut self, id: u8, cast_bar_audio: bool, now: NaiveDateTime) -> bool {
        let voiced = cast_bar_audio || block_audio(&self.run.active_timers, id).is_some_and(|a| a.voice.is_some());
        let Some(cue) = self.run.block_cues.iter_mut().find(|c| c.id == id) else {
            return false;
        };
        let owed = voiced && !cue.said.sound_fired;
        cue.said.sound_fired |= owed;
        if owed {
            cue.cued_turn.get_or_insert(now);
        }
        owed
    }

    pub(in crate::timers) fn block_countdowns(
        &mut self,
        now: NaiveDateTime,
    ) -> Vec<(CountdownOwner, NaiveDateTime, SpokenNumber)> {
        let mut out = Vec::new();
        for cue in &mut self.run.block_cues {
            let Some(audio) = block_audio(&self.run.active_timers, cue.id) else {
                continue;
            };
            let Some(voice) = audio.voice else {
                continue;
            };
            let remaining = secs_until(audio.turn, now);
            if let Some(seconds) = cue.said.countdown_due(self.display.block_countdown, remaining) {
                cue.cued_turn.get_or_insert(audio.turn);
                out.push((
                    CountdownOwner::Block(cue.id),
                    audio.turn,
                    SpokenNumber {
                        id: audio.key.definition_id.clone(),
                        seconds,
                        voice: voice.to_string(),
                    },
                ));
            }
        }
        out
    }

    pub(in crate::timers) fn block_sounds(&mut self, now: NaiveDateTime) -> Vec<FiredAlert> {
        let mut out = Vec::new();
        for cue in &mut self.run.block_cues {
            let Some(audio) = block_audio(&self.run.active_timers, cue.id) else {
                continue;
            };
            if audio.voice.is_none() || cue.said.sound_fired || secs_until(audio.turn, now) > 0.0 {
                continue;
            }
            cue.said.sound_fired = true;
            cue.cued_turn.get_or_insert(audio.turn);
            let bar = &self.run.active_timers[audio.key];
            out.push(FiredAlert {
                audio_enabled: true,
                audio_file: Some(self.display.block_sound.clone()),
                ..bar.alert(String::new(), now)
            });
        }
        out
    }
}
