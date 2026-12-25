use baras_types::EffectModifier;

use crate::dsl::Condition;
use crate::dsl::rules::{Finding, Known, Place, Spot, TriggerCheck};
use crate::effects::EffectDefinition;

pub(super) fn check_effect(effect: &EffectDefinition, index: usize) -> Vec<Finding> {
    let mut out = Vec::new();
    let known = Known(None);
    let spot = Spot::new(&effect.id, "effect", index);
    let trigger = TriggerCheck {
        place: Place::Effect,
        known,
        may_be_empty: !effect.refresh_abilities.is_empty(),
    };
    trigger.run(&effect.trigger, &spot.key("trigger"), &mut out);
    conditions(&effect.conditions, &spot.key("conditions"), &mut out);
    for (i, modifier) in effect.modifiers.iter().enumerate() {
        let spot = spot.key("modifiers").at(i);
        match &modifier.trigger {
            Some(trigger) => {
                TriggerCheck::new(Place::EffectModifier, known).run(trigger, &spot.key("trigger"), &mut out);
            }
            None if !is_flat(modifier) => out.push(spot.warning(
                "ignored-field",
                "without `trigger` only `adjust_duration_secs` and `conditions` are used",
            )),
            None => {}
        }
        conditions(&modifier.conditions, &spot.key("conditions"), &mut out);
    }
    out
}

/// Has only what a modifier without a trigger uses
fn is_flat(modifier: &EffectModifier) -> bool {
    !modifier.cancel
        && !modifier.refill_duration
        && !modifier.requires_crit
        && modifier.max_duration_secs.is_none()
        && modifier.retrigger_lockout_secs.is_none()
}

fn conditions(list: &[Condition], spot: &Spot, out: &mut Vec<Finding>) {
    for (i, item) in list.iter().enumerate() {
        condition(item, &spot.at(i), out);
    }
}

fn condition(item: &Condition, spot: &Spot, out: &mut Vec<Finding>) {
    match item {
        Condition::Talent { .. } | Condition::Gear { .. } => {}
        Condition::Discipline { disciplines } => {
            if disciplines.is_empty() {
                let spot = spot.key("disciplines");
                out.push(spot.error("empty-list", "an empty list is never true"));
            }
        }
        Condition::AllOf { conditions: list } => conditions(list, &spot.key("conditions"), out),
        Condition::AnyOf { conditions: list } => {
            let spot = spot.key("conditions");
            if list.is_empty() {
                out.push(spot.error("empty-list", "an empty list is never true"));
            }
            conditions(list, &spot, out);
        }
        Condition::Not { condition: inner } => condition(inner, &spot.key("condition"), out),
        _ => {
            let message = format!("`{}` only works in encounters", item.type_name());
            out.push(spot.error("never-true", message));
        }
    }
}
