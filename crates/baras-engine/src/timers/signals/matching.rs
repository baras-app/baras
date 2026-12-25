use crate::dsl::Trigger;
use crate::encounter::{CombatEncounter, mechanics};

use crate::timers::TimerDefinition;

/// `matches` judges each branch of an `any_of` alone, with that branch's own filters
pub(in crate::timers) fn any_branch(trigger: &Trigger, matches: &impl Fn(&Trigger) -> bool) -> bool {
    match trigger {
        Trigger::AnyOf { conditions } => conditions.iter().any(|branch| any_branch(branch, matches)),
        _ => matches(trigger),
    }
}

/// `fresh_snapshot` answers `TimerTimeRemaining` conditions instead of the encounter's cached snapshot, which is
/// stale while timers expire mid-processing.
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
