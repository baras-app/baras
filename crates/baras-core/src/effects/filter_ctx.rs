use std::collections::HashSet;
use std::sync::Arc;

use crate::combat_log::EntityType;
use crate::context::IStr;
use crate::dsl::triggers::matches_position_constraints;
use crate::dsl::{EntityDefinition, EntityFilter, Trigger};
use crate::encounter::matching::EntityFilterMatching;
use crate::encounter::{CombatEncounter, PvpFactionMap};

#[derive(Debug, Clone, Copy)]
pub(super) struct EntityInfo {
    pub id: i64,
    /// NPC class/template ID (0 for players/companions)
    pub npc_id: i64,
    pub entity_type: EntityType,
    pub name: IStr,
}

pub(super) struct FilterCtx<'a> {
    encounter: &'a CombatEncounter,
    entities: &'a [EntityDefinition],
    boss_ids: Arc<HashSet<i64>>,
    pvp_factions: Option<&'a PvpFactionMap>,
    local_player_id: Option<i64>,
    current_target_id: Option<i64>,
}

impl<'a> FilterCtx<'a> {
    pub fn new(encounter: &'a CombatEncounter, local_player_id: Option<i64>, current_target_id: Option<i64>) -> Self {
        Self {
            encounter,
            entities: Self::entities(encounter),
            boss_ids: encounter.roster.boss_entity_ids(),
            pvp_factions: encounter.pvp_faction_context(),
            local_player_id,
            current_target_id,
        }
    }

    fn entities(encounter: &'a CombatEncounter) -> &'a [EntityDefinition] {
        // get(): the index can be stale after boss definitions reload
        encounter
            .active_boss_idx()
            .and_then(|idx| encounter.boss_definitions().get(idx))
            .map_or(&[], |def| def.entities.as_slice())
    }

    pub fn in_position(&self, trigger: &Trigger, source_id: i64, target_id: i64) -> bool {
        let position = |id| self.encounter.roster.entity_position(id);
        matches_position_constraints(trigger.position_constraints(), position(source_id), position(target_id))
    }

    pub fn matches(&self, filter: &EntityFilter, e: EntityInfo) -> bool {
        filter.is_any()
            || filter.matches(
                self.entities,
                e.id,
                e.entity_type,
                e.name,
                e.npc_id,
                self.local_player_id,
                self.current_target_id,
                &self.boss_ids,
                self.pvp_factions,
            )
    }
}
