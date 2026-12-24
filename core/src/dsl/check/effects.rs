use super::finding::{Finding, Spot};
use super::place::Place;
use super::reference::Known;
use super::trigger::TriggerCheck;
use crate::dsl::Trigger;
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
    if effect.is_alert
        && let Trigger::AbilityCast { target, .. } = &effect.trigger
        && !target.is_any()
    {
        let message = "ignored for an alert on `ability_cast`";
        out.push(spot.key("trigger").key("target").warning("ignored-field", message));
    }
    for (i, modifier) in effect.modifiers.iter().enumerate() {
        let spot = spot.key("modifiers").at(i).key("trigger");
        TriggerCheck::new(Place::EffectModifier, known).run(&modifier.trigger, &spot, &mut out);
    }
    out
}
