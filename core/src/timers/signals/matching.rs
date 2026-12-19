//! Timer matching and filtering utilities
//!
//! Contains entity filter matching and definition context checking.

use crate::dsl::EntityFilterMatching;
use crate::dsl::triggers::matches_position_constraints;
use crate::dsl::{EntityFilter, Trigger};
use crate::encounter::{CombatEncounter, mechanics};
use crate::signal_processor::trigger_eval::{FilterContext, Party};

use crate::timers::TimerDefinition;

/// Check if a trigger's position constraints and source/target filters pass.
/// Used by timers, phases, victory triggers, and counters.
pub fn matches_source_target_filters(trigger: &Trigger, ctx: &FilterContext, source: Party, target: Party) -> bool {
    // An absent filter passes
    let passes = |filter: Option<&EntityFilter>, party: Party| {
        filter.is_none_or(|filter| {
            filter.matches(
                ctx.entities,
                party.id,
                party.entity_type,
                party.name,
                party.npc_id,
                ctx.local_player_id,
                ctx.current_target_id,
                ctx.boss_entity_ids,
                ctx.pvp_factions.as_deref(),
            )
        })
    };
    matches_position_constraints(trigger.position_constraints(), source.pos, target.pos)
        && passes(trigger.source_filter(), source)
        && passes(trigger.target_filter(), target)
}

/// Check if a timer definition is active for the encounter. `fresh_snapshot`, when
/// given, answers `TimerTimeRemaining` conditions instead of the snapshot cached
/// on the encounter, which is stale while timers expire mid-processing.
pub(in crate::timers) fn is_definition_active(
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
