use std::collections::BTreeMap;
use std::sync::Arc;

use baras_types::history::{AreaSeen, InstanceVisit, TimerStart};
use hashbrown::HashSet;
use serde::{Deserialize, Serialize};

use super::{LiveInstance, SessionCache};
use crate::encounter::roster::PlayerInfo;
use crate::encounter::summary::{EncounterHistory, EncounterSummary, PullCounts};
use crate::encounter::{CombatEncounter, ShieldTracker};
use crate::state::AreaInfo;

/// What a session knows between two pulls. The finished ones are kept apart: the parse worker sends them anyway.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SessionState {
    player: PlayerInfo,
    player_initialized: bool,
    current_area: AreaInfo,
    /// Id of the encounter that waits for combat
    encounter_id: u64,
    /// Log ids
    dead_npcs: Vec<i64>,
    pull_counts: PullCounts,
    timer_start_fired: bool,
    timer_starts: Vec<TimerStart>,
    visits: Vec<InstanceVisit>,
    roaming: Option<InstanceVisit>,
    areas_seen: Vec<AreaSeen>,
    resumed_from: Option<String>,
    lineage: Option<LiveInstance>,
    instance_reset: bool,
    player_disciplines: BTreeMap<i64, PlayerInfo>,
    inferred_discipline_eviction_pending: bool,
    character_mismatch: bool,
    missing_area: bool,
    pvp_medals: u32,
    pvp_match_over: bool,
    shields: ShieldTracker,
}

impl SessionState {
    pub fn encounter_id(&self) -> u64 {
        self.encounter_id
    }
}

// Both ways name every field, so a new one does not compile until it is saved or left out on purpose
impl SessionCache {
    /// Right after a pull ended: nothing of the current encounter is kept but its id and the dead before it
    pub(crate) fn state(&self) -> SessionState {
        let Self {
            player,
            player_initialized,
            current_area,
            current,
            previous: _,
            next_encounter_id: _,
            encounter_history,
            // These three come with the area's definitions
            boss_definitions: _,
            timer_start: _,
            combat_end: _,
            timer_start_fired,
            timer_starts,
            visits,
            roaming,
            areas_seen,
            resumed_from,
            lineage,
            instance_reset,
            player_disciplines,
            inferred_discipline_eviction_pending,
            character_mismatch,
            missing_area,
            pvp_medals,
            pvp_match_over,
            shields,
        } = self;
        let mut dead_npcs: Vec<i64> = current.roster.prior_dead_npcs().iter().copied().collect();
        dead_npcs.sort_unstable();
        SessionState {
            player: player.clone(),
            player_initialized: *player_initialized,
            current_area: current_area.clone(),
            encounter_id: current.id,
            dead_npcs,
            pull_counts: encounter_history.pull_counts().clone(),
            timer_start_fired: *timer_start_fired,
            timer_starts: timer_starts.clone(),
            visits: visits.clone(),
            roaming: roaming.clone(),
            areas_seen: areas_seen.clone(),
            resumed_from: resumed_from.clone(),
            lineage: lineage.clone(),
            instance_reset: *instance_reset,
            player_disciplines: player_disciplines.iter().map(|(id, p)| (*id, p.clone())).collect(),
            inferred_discipline_eviction_pending: *inferred_discipline_eviction_pending,
            character_mismatch: *character_mismatch,
            missing_area: *missing_area,
            pvp_medals: *pvp_medals,
            pvp_match_over: *pvp_match_over,
            shields: shields.clone(),
        }
    }

    /// Still without definitions
    pub(crate) fn from_state(state: SessionState, fights: Vec<EncounterSummary>) -> Self {
        let SessionState {
            player,
            player_initialized,
            current_area,
            encounter_id,
            dead_npcs,
            pull_counts,
            timer_start_fired,
            timer_starts,
            visits,
            roaming,
            areas_seen,
            resumed_from,
            lineage,
            instance_reset,
            player_disciplines,
            inferred_discipline_eviction_pending,
            character_mismatch,
            missing_area,
            pvp_medals,
            pvp_match_over,
            shields,
        } = state;
        let mut cache = Self {
            player,
            player_initialized,
            current_area,
            current: CombatEncounter::new(encounter_id),
            previous: None,
            next_encounter_id: encounter_id,
            encounter_history: EncounterHistory::restored(fights, pull_counts),
            boss_definitions: Arc::default(),
            timer_start: None,
            combat_end: None,
            timer_start_fired,
            timer_starts,
            visits,
            roaming,
            areas_seen,
            resumed_from,
            lineage,
            instance_reset,
            player_disciplines: player_disciplines.into_iter().collect(),
            inferred_discipline_eviction_pending,
            character_mismatch,
            missing_area,
            pvp_medals,
            pvp_match_over,
            shields,
        };
        cache.current = cache.new_encounter(HashSet::from_iter(dead_npcs));
        cache
    }
}
