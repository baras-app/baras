//! Timer matching and filtering utilities
//!
//! Contains entity filter matching and definition context checking.

use std::collections::HashSet;

use crate::combat_log::{EntityType, Position};
use crate::context::IStr;
use crate::dsl::EntityDefinition;
use crate::dsl::EntityFilterMatching;
use crate::dsl::Trigger;
use crate::dsl::triggers::matches_position_constraints;
use crate::encounter::{CombatEncounter, mechanics};

use super::TimerDefinition;

/// Check if source/target filters pass for a trigger.
/// Used by timers, phases, victory triggers, and counters.
/// `source_pos`/`target_pos` are the entities' positions for position
/// constraint checks; pass `None` when unknown (constraints then fail).
pub fn matches_source_target_filters(
    trigger: &Trigger,
    entities: &[EntityDefinition],
    source_id: i64,
    source_type: EntityType,
    source_name: IStr,
    source_npc_id: i64,
    target_id: i64,
    target_type: EntityType,
    target_name: IStr,
    target_npc_id: i64,
    local_player_id: Option<i64>,
    current_target_id: Option<i64>,
    boss_entity_ids: &HashSet<i64>,
    pvp_factions: Option<&crate::encounter::PvpFactionMap>,
    source_pos: Option<Position>,
    target_pos: Option<Position>,
) -> bool {
    // Position constraints (empty list passes)
    if !matches_position_constraints(trigger.position_constraints(), source_pos, target_pos) {
        return false;
    }

    // Check source filter if present (None = any, passes)
    if let Some(source_filter) = trigger.source_filter()
        && !source_filter.matches(
            entities,
            source_id,
            source_type,
            source_name,
            source_npc_id,
            local_player_id,
            current_target_id,
            boss_entity_ids,
            pvp_factions,
        )
    {
        return false;
    }

    // Check target filter if present (None = any, passes)
    if let Some(target_filter) = trigger.target_filter()
        && !target_filter.matches(
            entities,
            target_id,
            target_type,
            target_name,
            target_npc_id,
            local_player_id,
            current_target_id,
            boss_entity_ids,
            pvp_factions,
        )
    {
        return false;
    }

    true
}

/// Check if a timer definition is active for the encounter. `fresh_snapshot`, when
/// given, answers `TimerTimeRemaining` conditions instead of the snapshot cached
/// on the encounter, which is stale while timers expire mid-processing.
pub(super) fn is_definition_active(
    def: &TimerDefinition,
    enc: &CombatEncounter,
    fresh_snapshot: Option<&hashbrown::HashMap<String, f32>>,
) -> bool {
    let boss = enc.active_boss_definition();
    if !def.enabled
        || !def.is_active_for_context(
            enc.ident.area_id,
            enc.ident.area_name.as_deref(),
            boss.map(|b| b.name.as_str()),
            boss.map(|b| b.id.as_str()),
            enc.ident.difficulty,
        )
    {
        return false;
    }
    let counter = def.counter_condition.as_ref();
    match fresh_snapshot {
        Some(snapshot) => mechanics::evaluate_merged_conditions_with_timer_snapshot(
            enc,
            &def.conditions,
            &def.phases,
            counter,
            snapshot,
        ),
        None => mechanics::evaluate_merged_conditions(enc, &def.conditions, &def.phases, counter),
    }
}
