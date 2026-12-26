use hashbrown::{HashMap, HashSet};

use crate::dsl::Condition;
use crate::fight::Fight;

/// AND'd; empty = true. `timers_left` answers `TimerTimeRemaining`: `enc.mechanics.timer_remaining`, or a fresh list
/// while timers expire.
pub fn evaluate_conditions(enc: &Fight, conditions: &[Condition], timers_left: &HashMap<String, f32>) -> bool {
    conditions.iter().all(|c| holds(enc, c, timers_left))
}

fn holds(enc: &Fight, condition: &Condition, timers_left: &HashMap<String, f32>) -> bool {
    match condition {
        Condition::PhaseActive { phase_ids } => enc.mechanics.is_in_any_phase(phase_ids),

        Condition::CounterCompare {
            counter_id,
            operator,
            value,
        } => operator.evaluate(enc.mechanics.get_counter(counter_id), *value),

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
        } => timers_left
            .get(timer_id)
            .is_some_and(|&left| operator.evaluate_f32(left, *value)),

        Condition::EntitiesSeen { selector } => {
            let ids = boss_entity_class_ids(enc, selector);
            enc.roster.npcs.values().any(|npc| ids.contains(&npc.npc_id))
        }

        Condition::EntitiesDead { selector } => {
            let ids = boss_entity_class_ids(enc, selector);
            let mut instances = enc
                .roster
                .npcs
                .values()
                .filter(|npc| ids.contains(&npc.npc_id))
                .peekable();
            instances.peek().is_some() && instances.all(|npc| npc.is_down())
        }

        Condition::Discipline { disciplines } => {
            (enc.roster.local_discipline).is_some_and(|own| disciplines.contains(&own))
        }

        Condition::Talent { .. }
        | Condition::Gear { .. }
        | Condition::EffectActive { .. }
        | Condition::EffectStacks { .. }
        | Condition::AbilityUsed { .. }
        | Condition::Health { .. } => false,

        Condition::AllOf { conditions } => evaluate_conditions(enc, conditions, timers_left),
        Condition::AnyOf { conditions } => conditions.iter().any(|c| holds(enc, c, timers_left)),
        Condition::Not { condition } => !holds(enc, condition, timers_left),
    }
}

fn boss_entity_class_ids(enc: &Fight, names: &[String]) -> HashSet<i64> {
    enc.active_boss_definition()
        .into_iter()
        .flat_map(|def| def.entities.iter())
        .filter(|e| names.contains(&e.name))
        .flat_map(|e| e.ids.iter().copied())
        .collect()
}
