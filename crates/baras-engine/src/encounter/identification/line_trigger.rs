use crate::dsl::triggers::matches_position_constraints;
use crate::dsl::{Trigger, TriggerExt};
use crate::encounter::matching::filters_match;
use crate::encounter::matching::trigger_eval::FilterContext;
use crate::game_data::{effect_id, effect_type_id};
use crate::intern::resolve;
use crate::log::CombatEvent;

/// For `encounter_trigger` alone, which is asked before the line has its signals. Some of those lines never have one:
/// Dxun's "Attack Me" threat has no source.
pub(super) fn line_fires(trigger: &Trigger, event: &CombatEvent, ctx: &FilterContext) -> bool {
    // AnyOf first: the matches_* methods recurse into AnyOf for IDs, but filters_pass would use AnyOf's own
    // (empty) filters and bypass inner source/target constraints.
    if let Trigger::AnyOf { conditions } = trigger {
        return conditions.iter().any(|c| line_fires(c, event, ctx));
    }

    // SWTOR logs self as target for most ability activations, so target filtering is unreliable here
    if event.effect.effect_id == effect_id::ABILITYACTIVATE {
        let action_id = event.action.action_id as u64;
        let action_name = resolve(event.action.name);
        if trigger.matches_ability(action_id, Some(action_name)) && filters_pass(trigger, event, ctx) {
            return true;
        }
    }

    if event.effect.type_id == effect_type_id::APPLYEFFECT && event.effect.effect_id == effect_id::DAMAGE {
        let action_id = event.action.action_id as u64;
        let action_name = resolve(event.action.name);
        if trigger.matches_damage_taken(action_id, Some(action_name), event.details.trigger_defense_type())
            && filters_pass(trigger, event, ctx)
        {
            return true;
        }
    }

    if event.effect.type_id == effect_type_id::APPLYEFFECT {
        let eff_id = event.effect.effect_id as u64;
        let eff_name = resolve(event.effect.effect_name);
        if trigger.matches_effect_applied(eff_id, Some(eff_name)) && filters_pass(trigger, event, ctx) {
            return true;
        }
    }

    if event.effect.type_id == effect_type_id::EVENT
        && (event.effect.effect_id == effect_id::MODIFYTHREAT || event.effect.effect_id == effect_id::TAUNT)
    {
        let action_id = event.action.action_id as u64;
        let action_name = resolve(event.action.name);
        if trigger.matches_threat_modified(action_id, Some(action_name), event.details.threat)
            && filters_pass(trigger, event, ctx)
        {
            return true;
        }
    }

    if event.effect.effect_id == effect_id::TARGETSET
        && trigger.matches_target_set(
            ctx.entities,
            event.source_entity.class_id,
            Some(resolve(event.source_entity.name)),
        )
        && filters_pass(trigger, event, ctx)
    {
        return true;
    }

    if event.effect.type_id == effect_type_id::REMOVEEFFECT {
        let eff_id = event.effect.effect_id as u64;
        let eff_name = resolve(event.effect.effect_name);
        if trigger.matches_effect_removed(eff_id, Some(eff_name)) && filters_pass(trigger, event, ctx) {
            return true;
        }
    }

    false
}

/// Position constraints read straight off the line
fn filters_pass(trigger: &Trigger, event: &CombatEvent, ctx: &FilterContext) -> bool {
    matches_position_constraints(
        trigger.position_constraints(),
        event.source_entity.position,
        event.target_entity.position,
    ) && filters_match(
        trigger,
        ctx,
        (&event.source_entity).into(),
        (&event.target_entity).into(),
    )
}
