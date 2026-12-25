//! Bars of equal-priority abilities that wait for one boss turn. Their sounds: `audio/block_cue.rs`

use std::collections::HashMap;

use chrono::NaiveDateTime;

use super::{ActiveTimer, TimerKey, TimerManager};

/// Forecasts this close together are the same boss turn (a model's `tie_window` puts an ability that comes ready just
/// after the turn starts up to that long behind it)
const TIE_SLOT_MS: i64 = 800;
/// Shown zeros this close together (one boss GCD) are due at the same turn of a block
const BLOCK_TURN_MS: i64 = 1500;
/// A bar in a block whose forecast stays far out and uncontested this long has left the pool
const BLOCK_RELEASE_MS: i64 = 6000;

impl TimerManager {
    /// Soonest first: bars forecast into the same slot get the same id
    pub(super) fn group_ties(&mut self) {
        let mut slots: Vec<NaiveDateTime> = self.run.active_timers.values().filter_map(|t| t.tie_slot).collect();
        slots.sort_unstable();
        slots.dedup_by(|later, first| (*later - *first).num_milliseconds() <= TIE_SLOT_MS);
        for timer in self.run.active_timers.values_mut() {
            timer.tie = timer.tie_slot.map_or(0, |slot| {
                let before = slots.partition_point(|s| (slot - *s).num_milliseconds() > TIE_SLOT_MS);
                (before + 1).min(u8::MAX as usize) as u8
            });
        }
    }

    /// Bars sharing a slot become a block near their zero: the boss's pool of equal-priority abilities ready for its
    /// next turn. A member stays whatever later forecasts say (a tie on the edge flips with every cast), until its
    /// own cast or the model drops it. A bar joins when it shares a slot with a member and is due at the block's next
    /// turn; one due a turn later (still on cooldown) waits in a block of its own
    pub(super) fn latch_blocks(&mut self, now: NaiveDateTime) {
        if self.run.blocks.is_empty() && self.run.active_timers.values().all(|t| t.tie == 0) {
            return;
        }
        let mut blocks = std::mem::take(&mut self.run.blocks);
        let far = |timer: &ActiveTimer| timer.shown_remaining_secs(now) > baras_types::SLOT_SHOW_SECS;
        let same_turn = |a: NaiveDateTime, b: NaiveDateTime| (a - b).num_milliseconds().abs() <= BLOCK_TURN_MS;

        // uncontested and far out again for a while: the forecast moved away for good (a stage change), not a tie on
        // the edge flipping with the next cast
        for timer in self.run.active_timers.values_mut().filter(|t| t.block != 0) {
            let away = timer.tie == 0 && far(timer);
            timer.away_since = away.then(|| timer.away_since.unwrap_or(now));
            let gone = timer
                .away_since
                .is_some_and(|since| (now - since).num_milliseconds() >= BLOCK_RELEASE_MS);
            if timer.is_dropped() || gone {
                timer.block = 0;
                timer.away_since = None;
            }
        }
        // (block, slot, zero) of every bar in a block
        let bars = |timers: &HashMap<TimerKey, ActiveTimer>| -> Vec<(u8, u8, NaiveDateTime)> {
            timers
                .values()
                .filter(|t| t.block != 0)
                .map(|t| (t.block, t.tie, t.shown_end().max(now)))
                .collect()
        };
        // a block's next turn: its soonest bar
        let turn = |bars: &[(u8, u8, NaiveDateTime)], id: u8| bars.iter().filter(|b| b.0 == id).map(|b| b.2).min();

        // blocks sharing a slot and due together are one pool: the younger joins the older (oldest first)
        let latched = bars(&self.run.active_timers);
        for (i, older) in blocks.iter().enumerate() {
            for younger in &blocks[i + 1..] {
                let shares = latched
                    .iter()
                    .any(|a| a.0 == *older && a.1 != 0 && latched.iter().any(|b| b.0 == *younger && b.1 == a.1));
                if shares
                    && let (Some(a), Some(b)) = (turn(&latched, *older), turn(&latched, *younger))
                    && same_turn(a, b)
                {
                    for timer in self.run.active_timers.values_mut().filter(|t| t.block == *younger) {
                        timer.block = *older;
                    }
                }
            }
        }

        let mut latched = bars(&self.run.active_timers);
        for timer in self.run.active_timers.values_mut() {
            if timer.block != 0 || timer.tie == 0 || far(timer) || timer.is_dropped() || timer.is_held(now) {
                continue;
            }
            let zero = timer.shown_end().max(now);
            let joins = blocks.iter().copied().find(|id| {
                latched.iter().any(|b| b.0 == *id && b.1 == timer.tie)
                    && turn(&latched, *id).is_some_and(|t| same_turn(t, zero))
            });
            timer.block = joins.unwrap_or_else(|| {
                self.last_block = self.last_block % u8::MAX + 1;
                blocks.push(self.last_block);
                self.last_block
            });
            latched.push((timer.block, timer.tie, zero));
        }
        blocks.retain(|id| self.run.active_timers.values().any(|t| t.block == *id));
        self.run.blocks = blocks;
    }
}
