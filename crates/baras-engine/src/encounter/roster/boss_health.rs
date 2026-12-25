use baras_types::OverlayHealthEntry;
use hashbrown::HashMap;

use crate::encounter::CombatEncounter;

use super::PlayerInfo;
use super::npc_state::{NpcState, boss_states};

/// `disciplines` is the session registry (source of truth for roles); the encounter's player records are the
/// fallback.
pub(crate) fn boss_health(enc: &CombatEncounter, disciplines: &HashMap<i64, PlayerInfo>) -> Vec<OverlayHealthEntry> {
    boss_states(enc, disciplines)
        .into_iter()
        .map(OverlayHealthEntry::from)
        .collect()
}

impl From<NpcState<'_>> for OverlayHealthEntry {
    fn from(npc: NpcState) -> Self {
        Self {
            entity_id: npc.entity_id,
            name: npc.name.to_string(),
            target_name: npc
                .target
                .filter(|target| target.is_player)
                .and_then(|target| target.name)
                .map(str::to_string),
            target_role: npc.target.and_then(|target| target.discipline).map(|d| d.role()),
            current: npc.hp,
            max: npc.max_hp,
            hp_markers: npc.hp_markers.into_iter().cloned().collect(),
            active_shields: npc.shields,
            pushes_at: npc.pushes_at,
        }
    }
}
