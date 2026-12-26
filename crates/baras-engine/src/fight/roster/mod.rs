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

use hashbrown::{HashMap, HashSet};

use crate::game_data::Discipline;
use baras_types::Position;

pub use baras_types::{ActiveShield, NpcHealth};
pub(crate) use boss_health::boss_health;
pub(crate) use deaths::{check_all_players_dead, death_list, drop_deaths_after, set_entity_death};
pub use entity_info::{NpcInfo, PlayerInfo};
pub(crate) use events::{handle_entity_lifecycle, handle_npc_first_seen, handle_target_changed, handle_zero_hp_deaths};
pub(crate) use npc_state::npc_states;
pub use npc_state::{NpcState, Target};
pub use player_gear::PlayerGear;
pub use player_state::PlayerState;
pub(crate) use player_state::player_states;
pub(crate) use tracking::{track_event_entities, update_entity_hp};

#[derive(Debug, Clone, Default)]
pub struct Roster {
    pub players: HashMap<i64, PlayerInfo>,
    /// Of the player who logs. None while the log has not said it
    pub local_discipline: Option<Discipline>,
    /// Logged at this pull's start, by player log id
    pub gear: HashMap<i64, PlayerGear>,
    pub npcs: HashMap<i64, NpcInfo>,
    /// Already announced with `NpcFirstSeen`
    pub seen_npc_instances: std::collections::HashSet<i64>,
    /// TargetSet events that arrived before InCombat
    pub(in crate::fight) pending_npc_targets: HashMap<i64, i64>,
    /// Updated every event
    pub(in crate::fight) entity_positions: HashMap<i64, Position>,
    /// Dead at the end of the prior encounter, so a quick next pull does not register them again
    pub(in crate::fight) prior_dead_npc_log_ids: HashSet<i64>,
    /// Sticky: once true, stays true
    pub all_players_dead: bool,
    /// `(player id, combat secs, killer id)` in order; killer is 0 when inferred from 0 HP
    pub deaths: Vec<(i64, f32, i64)>,
    boss_ids: std::collections::HashSet<i64>,
    /// Registered since the last `refresh_boss_ids`: filters see a new boss only from there on
    new_boss_ids: Vec<i64>,
}
