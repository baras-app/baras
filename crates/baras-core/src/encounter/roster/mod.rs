mod boss_health;
mod deaths;
#[cfg(test)]
mod deaths_tests;
pub mod entity_info;
mod events;
mod npc_state;
pub mod player_gear;
mod player_state;
mod tracking;

use std::sync::Arc;

use hashbrown::{HashMap, HashSet};

use crate::combat_log::Position;

pub(crate) use boss_health::boss_health;
pub use boss_health::{ActiveShield, OverlayHealthEntry};
pub(crate) use deaths::{check_all_players_dead, death_list, drop_deaths_after, set_entity_death};
pub use entity_info::{NpcInfo, PlayerInfo};
pub(crate) use events::{handle_entity_lifecycle, handle_npc_first_seen, handle_target_changed, handle_zero_hp_deaths};
pub(crate) use npc_state::npc_states;
pub use npc_state::{NpcState, Target};
pub use player_gear::PlayerGear;
pub use player_state::PlayerState;
pub(crate) use player_state::player_states;
pub(crate) use tracking::{track_event_entities, update_entity_hp};

#[derive(Debug, Clone)]
pub struct Roster {
    pub players: HashMap<i64, PlayerInfo>,
    /// Logged at this pull's start, by player log id
    pub gear: HashMap<i64, PlayerGear>,
    pub npcs: HashMap<i64, NpcInfo>,
    /// Already announced with `NpcFirstSeen`
    pub seen_npc_instances: std::collections::HashSet<i64>,
    /// TargetSet events that arrived before InCombat
    pub(in crate::encounter) pending_npc_targets: HashMap<i64, i64>,
    /// Updated every event. Arc so FilterContexts can hold a cheap clone across mutable-cache borrows;
    /// `Arc::make_mut` never copies in practice since clones are transient.
    pub(in crate::encounter) entity_positions: Arc<HashMap<i64, Position>>,
    /// Dead at the end of the prior encounter, so a quick next pull does not register them again
    pub(in crate::encounter) prior_dead_npc_log_ids: HashSet<i64>,
    /// Sticky: once true, stays true
    pub all_players_dead: bool,
    /// `(player id, combat secs, killer id)` in order; killer is 0 when inferred from 0 HP
    pub deaths: Vec<(i64, f32, i64)>,
    /// `npcs` is append-only within an encounter and `is_boss` is fixed per entry, so `npcs.len()` is an exact
    /// staleness key.
    boss_ids_cache: Arc<std::collections::HashSet<i64>>,
    boss_ids_cache_len: usize,
}

impl Default for Roster {
    fn default() -> Self {
        Self {
            players: HashMap::new(),
            gear: HashMap::new(),
            npcs: HashMap::new(),
            seen_npc_instances: std::collections::HashSet::new(),
            pending_npc_targets: HashMap::new(),
            entity_positions: Arc::new(HashMap::new()),
            prior_dead_npc_log_ids: HashSet::new(),
            all_players_dead: false,
            deaths: Vec::new(),
            boss_ids_cache: Arc::new(std::collections::HashSet::new()),
            boss_ids_cache_len: usize::MAX,
        }
    }
}
