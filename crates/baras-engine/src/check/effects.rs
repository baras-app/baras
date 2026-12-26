use baras_types::{AlertMoment, EffectAlert, EffectHolder, EffectModifier};

use crate::dsl::rules::{Finding, Known, Place, Spot, TriggerCheck};
use crate::dsl::{Condition, Trigger};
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
    conditions(&effect.conditions, &spot.key("conditions"), false, &mut out);
    if effect.conditions.is_empty() && effect.trigger.any_branch(&|t| matches!(t, Trigger::While)) {
        out.push(spot.error("empty-list", "a `while` trigger needs `conditions`"));
    }
    let adds_charges = effect.modifiers.iter().any(|m| m.add_charges > 0);
    if effect.duration_secs.is_none() && (adds_charges || effect.max_charges.is_some()) {
        let message = "charges are ignored, they need the `duration_secs` one takes to come back";
        out.push(spot.warning("ignored-field", message));
    }
    for (i, modifier) in effect.modifiers.iter().enumerate() {
        let spot = spot.key("modifiers").at(i);
        match &modifier.trigger {
            Some(trigger) => {
                TriggerCheck::new(Place::EffectModifier, known).run(trigger, &spot.key("trigger"), &mut out);
                per_stack(modifier, trigger, &spot, &mut out);
                if modifier.add_charges > 0 {
                    let message = "ignored, only a modifier without `trigger` adds charges";
                    out.push(spot.key("add_charges").warning("ignored-field", message));
                }
            }
            None if !is_flat(modifier) => out.push(spot.warning(
                "ignored-field",
                "without `trigger` only `adjust_duration_secs`, `add_charges` and `conditions` are used",
            )),
            None => {}
        }
        let has_hit_target = modifier.trigger.as_ref().is_some_and(Trigger::has_hit_target);
        conditions(&modifier.conditions, &spot.key("conditions"), has_hit_target, &mut out);
    }
    for (i, item) in effect.alerts.iter().enumerate() {
        let spot = spot.key("alerts").at(i);
        alert(item, effect, &spot, &mut out);
        conditions(&item.conditions, &spot.key("conditions"), false, &mut out);
    }
    out
}

fn alert(alert: &EffectAlert, effect: &EffectDefinition, spot: &Spot, out: &mut Vec<Finding>) {
    if effect.is_alert {
        if alert.on != AlertMoment::Start {
            let message = "ignored, the alerts of an `is_alert` effect all fire with its trigger";
            out.push(spot.key("on").warning("ignored-field", message));
        }
        return;
    }
    let is_countdown = alert.on == AlertMoment::Countdown;
    let needs_time = is_countdown || matches!(alert.on, AlertMoment::Ready | AlertMoment::EndedEarly);
    if needs_time && effect.duration_secs.is_none() {
        out.push(spot.warning("never-fires", "never fires, the effect has no `duration_secs`"));
    }
    if is_countdown && alert.secs.is_none_or(|secs| secs <= 0.0) {
        out.push(spot.warning("never-fires", "a `countdown` needs `secs`"));
    }
    if alert.on.counts_stacks() && alert.stacks.is_none_or(|stacks| stacks == 0) {
        out.push(spot.warning("never-fires", "a stack alert needs `stacks` of 1 or more"));
    }
    for (key, is_set, is_used) in [
        ("stacks", alert.stacks.is_some(), alert.on.counts_stacks()),
        ("secs", alert.secs.is_some(), is_countdown),
        ("countdown_voice", alert.countdown_voice.is_some(), is_countdown),
    ] {
        if is_set && !is_used {
            out.push(spot.key(key).warning("ignored-field", "ignored at this moment"));
        }
    }
}

fn per_stack(modifier: &EffectModifier, trigger: &Trigger, spot: &Spot, out: &mut Vec<Finding>) {
    if !modifier.per_stack {
        return;
    }
    let message = if !trigger.has_stacks() {
        "ignored, only `effect_applied`, `charges_changed` and `self_charges_changed` have stacks"
    } else if modifier.cancel || modifier.refill_duration {
        "ignored, it multiplies `adjust_duration_secs`"
    } else {
        return;
    };
    out.push(spot.key("per_stack").warning("ignored-field", message));
}

/// Has only what a modifier without a trigger uses
fn is_flat(modifier: &EffectModifier) -> bool {
    !modifier.cancel
        && !modifier.refill_duration
        && !modifier.requires_crit
        && !modifier.per_stack
        && modifier.max_duration_secs.is_none()
        && modifier.retrigger_lockout_secs.is_none()
}

fn conditions(list: &[Condition], spot: &Spot, has_hit_target: bool, out: &mut Vec<Finding>) {
    for (i, item) in list.iter().enumerate() {
        condition(item, &spot.at(i), has_hit_target, out);
    }
}

fn condition(item: &Condition, spot: &Spot, has_hit_target: bool, out: &mut Vec<Finding>) {
    if let Condition::EffectActive { on, .. } | Condition::EffectStacks { on, .. } | Condition::Health { on, .. } = item
        && *on == EffectHolder::HitTarget
        && !has_hit_target
    {
        let message = "`hit_target` only works in a modifier whose trigger is damage, healing or an effect";
        out.push(spot.key("on").error("never-true", message));
    }
    match item {
        Condition::Talent { .. } | Condition::Gear { .. } | Condition::Health { .. } | Condition::InPvp => {}
        Condition::AbilityUsed { abilities, .. } => {
            if abilities.is_empty() {
                let spot = spot.key("abilities");
                out.push(spot.error("empty-list", "an empty list is never true"));
            }
        }
        Condition::EffectActive { effects, .. } | Condition::EffectStacks { effects, .. } => {
            if effects.is_empty() {
                out.push(
                    spot.key("effects")
                        .error("empty-list", "an empty list matches no effect"),
                );
            }
        }
        Condition::Discipline { disciplines } => {
            if disciplines.is_empty() {
                let spot = spot.key("disciplines");
                out.push(spot.error("empty-list", "an empty list is never true"));
            }
        }
        Condition::AllOf { conditions: list } => conditions(list, &spot.key("conditions"), has_hit_target, out),
        Condition::AnyOf { conditions: list } => {
            let spot = spot.key("conditions");
            if list.is_empty() {
                out.push(spot.error("empty-list", "an empty list is never true"));
            }
            conditions(list, &spot, has_hit_target, out);
        }
        Condition::Not { condition: inner } => condition(inner, &spot.key("condition"), has_hit_target, out),
        _ => {
            let message = format!("`{}` only works in encounters", item.type_name());
            out.push(spot.error("never-true", message));
        }
    }
}
