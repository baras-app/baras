use hashbrown::HashSet;

use crate::dsl::CounterCondition;
use crate::encounter::CombatEncounter;

pub fn evaluate_condition(enc: &CombatEncounter, condition: &crate::dsl::Condition) -> bool {
    evaluate_condition_with_timer_snapshot(enc, condition, &enc.mechanics.timer_remaining)
}

/// For `process_expirations`: fresh timer state instead of the snapshot cached on the encounter before signal
/// dispatch.
pub fn evaluate_condition_with_timer_snapshot(
    enc: &CombatEncounter,
    condition: &crate::dsl::Condition,
    timer_snapshot: &hashbrown::HashMap<String, f32>,
) -> bool {
    use crate::dsl::Condition;
    match condition {
        Condition::PhaseActive { phase_ids } => enc.mechanics.is_in_any_phase(phase_ids),

        Condition::CounterCompare {
            counter_id,
            operator,
            value,
        } => {
            let current = enc.mechanics.get_counter(counter_id);
            operator.evaluate(current, *value)
        }

        Condition::CounterCompareCounter {
            counter_id,
            operator,
            other_counter_id,
        } => {
            let left = enc.mechanics.get_counter(counter_id);
            let right = enc.mechanics.get_counter(other_counter_id);
            operator.evaluate(left, right)
        }

        Condition::TimerTimeRemaining {
            timer_id,
            operator,
            value,
        } => {
            // The overridden snapshot, not enc.mechanics.timer_remaining
            match timer_snapshot.get(timer_id) {
                Some(&remaining) => operator.evaluate_f32(remaining, *value),
                None => false,
            }
        }

        Condition::EntitiesSeen { selector } => {
            let ids = boss_entity_class_ids(enc, selector);
            enc.roster.npcs.values().any(|npc| ids.contains(&npc.class_id))
        }

        Condition::EntitiesDead { selector } => {
            let ids = boss_entity_class_ids(enc, selector);
            let mut instances = enc
                .roster
                .npcs
                .values()
                .filter(|npc| ids.contains(&npc.class_id))
                .peekable();
            instances.peek().is_some() && instances.all(|npc| npc.is_dead || npc.current_hp <= 0)
        }

        Condition::AllOf { conditions } => conditions
            .iter()
            .all(|c| evaluate_condition_with_timer_snapshot(enc, c, timer_snapshot)),

        Condition::AnyOf { conditions } => conditions
            .iter()
            .any(|c| evaluate_condition_with_timer_snapshot(enc, c, timer_snapshot)),

        Condition::Not { condition } => !evaluate_condition_with_timer_snapshot(enc, condition, timer_snapshot),
    }
}

pub fn boss_entity_class_ids(enc: &CombatEncounter, names: &[String]) -> HashSet<i64> {
    enc.active_boss_definition()
        .into_iter()
        .flat_map(|def| def.entities.iter())
        .filter(|e| names.contains(&e.name))
        .flat_map(|e| e.ids.iter().copied())
        .collect()
}

/// AND'd; empty = true.
pub fn evaluate_conditions(enc: &CombatEncounter, conditions: &[crate::dsl::Condition]) -> bool {
    conditions.iter().all(|c| evaluate_condition(enc, c))
}

/// The `conditions` field plus legacy `phases` and `counter_condition`.
pub fn evaluate_merged_conditions(
    enc: &CombatEncounter,
    conditions: &[crate::dsl::Condition],
    phases: &[String],
    counter_condition: Option<&CounterCondition>,
) -> bool {
    evaluate_merged_conditions_with_timer_snapshot(
        enc,
        conditions,
        phases,
        counter_condition,
        &enc.mechanics.timer_remaining,
    )
}

/// For `process_expirations`: `TimerTimeRemaining` sees fresh timer state, not the snapshot cached before signal
/// dispatch.
pub fn evaluate_merged_conditions_with_timer_snapshot(
    enc: &CombatEncounter,
    conditions: &[crate::dsl::Condition],
    phases: &[String],
    counter_condition: Option<&CounterCondition>,
    timer_snapshot: &hashbrown::HashMap<String, f32>,
) -> bool {
    if !conditions
        .iter()
        .all(|c| evaluate_condition_with_timer_snapshot(enc, c, timer_snapshot))
    {
        return false;
    }

    if !phases.is_empty() && !enc.mechanics.is_in_any_phase(phases) {
        return false;
    }

    if let Some(cond) = counter_condition
        && !enc.mechanics.check_counter_condition(cond)
    {
        return false;
    }

    true
}
