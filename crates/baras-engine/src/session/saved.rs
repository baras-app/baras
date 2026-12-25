use baras_types::history::LogContinuity;
use hashbrown::HashMap;
use serde::{Deserialize, Serialize};

use super::{AreaInfo, InstanceLog};
use crate::encounter::ShieldTracker;
use crate::encounter::roster::PlayerInfo;
use crate::encounter::summary::PullCounts;

/// What a session knows between two pulls, all of it in every checkpoint
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavedSession {
    pub player: PlayerInfo,
    /// The log has named their class. `player.id` is there from the entry line on
    pub(super) player_confirmed: bool,
    pub current_area: AreaInfo,
    pub instances: InstanceLog,

    #[serde(with = "by_id")]
    pub player_disciplines: HashMap<i64, PlayerInfo>,
    /// Deferred from AreaEntered so the outgoing encounter's summary snapshots disciplines first.
    pub inferred_discipline_eviction_pending: bool,

    pub resumed_from: Option<String>,
    pub character_mismatch: bool,
    pub missing_area: bool,

    pub pvp_medals: u32,
    /// Match ended ("Rebirth"): no new PvP encounter until the next AreaEntered (would be an empty phantom)
    pub pvp_match_over: bool,

    pub shields: ShieldTracker,
}

/// A session right after a pull ended. The finished ones are kept apart: the parse worker sends them anyway.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SessionState {
    pub(super) saved: SavedSession,
    /// Id of the encounter that waits for combat
    pub(super) encounter_id: u64,
    /// Log ids
    pub(super) dead_npcs: Vec<i64>,
    pub(super) pull_counts: PullCounts,
}

impl SessionState {
    pub fn encounter_id(&self) -> u64 {
        self.encounter_id
    }
}

impl SavedSession {
    /// Who logs, once the log has named their class
    pub fn local_player(&self) -> Option<&PlayerInfo> {
        self.player_confirmed.then_some(&self.player)
    }

    /// Known before `local_player`
    pub fn local_player_id(&self) -> Option<i64> {
        Some(self.player.id).filter(|id| *id != 0)
    }

    pub fn set_player(&mut self, player: &PlayerInfo) {
        self.player.clone_from(player);
        self.player_confirmed = player.id != 0;
    }

    pub fn continuity(&self) -> LogContinuity {
        LogContinuity {
            mid_start: self.missing_area || self.resumed_from.is_some(),
            resumed_from: self.resumed_from.clone(),
            roaming: self.instances.roaming.clone(),
        }
    }

    /// Players can respec between PvP matches and enemies never emit a correcting DisciplineChanged.
    pub(super) fn evict_inferred_disciplines(&mut self) {
        self.inferred_discipline_eviction_pending = false;
        for player in self.player_disciplines.values_mut() {
            if player.discipline_inferred {
                player.discipline_id = 0;
                player.discipline_name.clear();
                player.discipline_inferred = false;
                player.discipline_candidates = 0;
            }
        }
    }
}

/// In order, so that the same session gives the same file
mod by_id {
    use std::collections::BTreeMap;

    use hashbrown::HashMap;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::encounter::roster::PlayerInfo;

    pub fn serialize<S: Serializer>(players: &HashMap<i64, PlayerInfo>, serializer: S) -> Result<S::Ok, S::Error> {
        players.iter().collect::<BTreeMap<_, _>>().serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<HashMap<i64, PlayerInfo>, D::Error> {
        let players = BTreeMap::<i64, PlayerInfo>::deserialize(deserializer)?;
        Ok(players.into_iter().collect())
    }
}
