use jiff::SignedDuration;
use std::cmp::Reverse;
use std::collections::VecDeque;

use crate::game_time::GameTime;
use serde::{Deserialize, Serialize};

/// "Recent" incoming damage window
pub const INCOMING_DAMAGE_WINDOW_SECS: i64 = 20;

/// Live: rate is windowed DTPS; finalized summaries: encounter-wide DTPS.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IncomingDamageRow {
    pub entity_id: i64,
    pub name: String,
    /// Effective DTPS
    pub rate: i64,
    pub total: i64,
}

/// Rate over a short sliding window (who is on you *right now*), totals for the whole encounter.
#[derive(Debug, Clone, Default)]
pub struct IncomingDamageTracker {
    totals: hashbrown::HashMap<i64, i64>,
    /// (timestamp, source entity id, effective damage)
    window: VecDeque<(GameTime, i64, i32)>,
}

impl IncomingDamageTracker {
    pub fn record(&mut self, timestamp: GameTime, source_id: i64, effective: i32) {
        *self.totals.entry(source_id).or_default() += effective as i64;
        self.window.push_back((timestamp, source_id, effective));
        self.trim(timestamp);
    }

    fn trim(&mut self, now: GameTime) {
        let cutoff = now - SignedDuration::from_secs(INCOMING_DAMAGE_WINDOW_SECS);
        while self.window.front().is_some_and(|(ts, _, _)| *ts < cutoff) {
            self.window.pop_front();
        }
    }

    /// Sorted by rate then total, descending. `now` is game time, not wall clock.
    pub(crate) fn snapshot(&self, now: GameTime) -> Vec<(i64, i64, i64)> {
        let cutoff = now - SignedDuration::from_secs(INCOMING_DAMAGE_WINDOW_SECS);
        let mut window_sums: hashbrown::HashMap<i64, i64> = hashbrown::HashMap::new();
        for (ts, source_id, effective) in &self.window {
            if *ts >= cutoff {
                *window_sums.entry(*source_id).or_default() += *effective as i64;
            }
        }
        let mut rows: Vec<(i64, i64, i64)> = self
            .totals
            .iter()
            .map(|(&id, &total)| {
                let rate = window_sums.get(&id).copied().unwrap_or(0) / INCOMING_DAMAGE_WINDOW_SECS;
                (id, rate, total)
            })
            .collect();
        rows.sort_unstable_by_key(|&(id, rate, total)| (Reverse(rate), Reverse(total), id));
        rows
    }

    pub(crate) fn totals(&self) -> &hashbrown::HashMap<i64, i64> {
        &self.totals
    }
}
