//! Only the PvP paths write it, and only in combat, so it stays empty in PvE and between rounds.

use chrono::NaiveDateTime;
use hashbrown::HashMap;
use serde::{Deserialize, Serialize};

/// Hitting an enemy within this long before they die earns a participation kill
pub(crate) const PARTICIPATION_WINDOW_MS: i64 = 15_000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PvpScore {
    pub killing_blows: u32,
    pub participation_kills: u32,
    pub deaths: u32,
    /// "Medals Earned This Match" charges, frozen when the round/match ends
    pub medals: u32,
    #[serde(skip)]
    last_hit: HashMap<i64, NaiveDateTime>,
}

impl PvpScore {
    /// The hit tracking only matters while the fight runs and is never saved
    pub(crate) fn counters(&self) -> Self {
        Self {
            killing_blows: self.killing_blows,
            participation_kills: self.participation_kills,
            deaths: self.deaths,
            medals: self.medals,
            last_hit: HashMap::new(),
        }
    }

    pub(crate) fn record_hit(&mut self, target_id: i64, at: NaiveDateTime) {
        self.last_hit.insert(target_id, at);
    }

    pub(crate) fn record_enemy_death(&mut self, target_id: i64, killer_id: i64, local_id: i64, at: NaiveDateTime) {
        if killer_id == local_id {
            self.killing_blows += 1;
        }
        if let Some(hit) = self.last_hit.remove(&target_id)
            && (at - hit).num_milliseconds() <= PARTICIPATION_WINDOW_MS
        {
            self.participation_kills += 1;
        }
    }

    pub(crate) fn record_local_death(&mut self) {
        self.deaths += 1;
    }
}
