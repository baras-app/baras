//! Who is in the fight and what shape they are in: players, NPCs, HP,
//! deaths, targets and positions

mod boss_health;
mod deaths;
#[cfg(test)]
mod deaths_tests;
pub mod entity_info;
mod events;
pub mod player_gear;
mod tracking;

use std::sync::Arc;

use hashbrown::{HashMap, HashSet};

use crate::combat_log::Position;

pub use boss_health::{ActiveShield, OverlayHealthEntry, boss_health};
pub(crate) use deaths::{check_all_players_dead, set_entity_death};
pub use entity_info::{NpcInfo, PlayerInfo};
pub(crate) use events::{handle_entity_lifecycle, handle_npc_first_seen, handle_target_changed, handle_zero_hp_deaths};
pub use player_gear::PlayerGear;
pub(crate) use tracking::{track_event_entities, update_entity_hp};

#[derive(Debug, Clone)]
pub struct Roster {
    /// Players in this encounter
    pub players: HashMap<i64, PlayerInfo>,
    /// Item rating and durability logged at this pull's start, by player log id
    pub gear: HashMap<i64, PlayerGear>,
    /// NPCs in this encounter
    pub npcs: HashMap<i64, NpcInfo>,
    /// NPC instance log IDs already announced with `NpcFirstSeen` in this encounter
    pub seen_npc_instances: std::collections::HashSet<i64>,
    /// Buffered NPC targets from TargetSet events that arrived before InCombat
    pub(in crate::encounter) pending_npc_targets: HashMap<i64, i64>,
    /// Last-known world position per entity log_id (updated every event).
    /// Arc so FilterContexts can hold a cheap refcount clone across
    /// mutable-cache borrows; `Arc::make_mut` never copies in practice since
    /// clones are transient within a single event's evaluation.
    pub(in crate::encounter) entity_positions: Arc<HashMap<i64, Position>>,
    /// NPC log_ids that were dead at the end of the prior encounter, so a quick
    /// next pull does not register them again
    pub(in crate::encounter) prior_dead_npc_log_ids: HashSet<i64>,
    /// Whether all players are dead (sticky - once true, stays true)
    pub all_players_dead: bool,
    /// `(player id, combat secs, killer id)` in order; killer is 0 when the
    /// death was inferred from 0 HP rather than a Death event
    pub deaths: Vec<(i64, f32, i64)>,
    /// Cached boss entity IDs. `npcs` is append-only within an encounter and
    /// `is_boss` is fixed per entry, so `npcs.len()` is an exact staleness key.
    /// Behind an `Arc` so hot-path trigger evaluation takes a refcount clone.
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
