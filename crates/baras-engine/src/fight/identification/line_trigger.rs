use crate::dsl::triggers::matches_position_constraints;
use crate::dsl::{Trigger, TriggerExt};
use crate::fight::matching::filters_match;
use crate::fight::matching::trigger_eval::FilterContext;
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
    if event.effect.id == effect_id::ABILITYACTIVATE {
        let ability_id = event.ability.id as u64;
        let ability_name = resolve(event.ability.name);
        if trigger.matches_ability(ability_id, Some(ability_name)) && filters_pass(trigger, event, ctx) {
            return true;
        }
    }

    if event.effect.type_id == effect_type_id::APPLYEFFECT && event.effect.id == effect_id::DAMAGE {
        let ability_id = event.ability.id as u64;
        let ability_name = resolve(event.ability.name);
        if trigger.matches_damage_taken(ability_id, Some(ability_name), event.details.trigger_defense_type())
            && filters_pass(trigger, event, ctx)
        {
            return true;
        }
    }

    if event.effect.type_id == effect_type_id::APPLYEFFECT {
        let eff_id = event.effect.id as u64;
        let eff_name = resolve(event.effect.name);
        if trigger.matches_effect_applied(eff_id, Some(eff_name)) && filters_pass(trigger, event, ctx) {
            return true;
        }
    }

    if event.effect.type_id == effect_type_id::EVENT
        && (event.effect.id == effect_id::MODIFYTHREAT || event.effect.id == effect_id::TAUNT)
    {
        let ability_id = event.ability.id as u64;
        let ability_name = resolve(event.ability.name);
        if trigger.matches_threat_modified(ability_id, Some(ability_name), event.details.threat)
            && filters_pass(trigger, event, ctx)
        {
            return true;
        }
    }

    if event.effect.id == effect_id::TARGETSET
        && trigger.matches_target_set(ctx.entities, event.source.npc_id, Some(resolve(event.source.name)))
        && filters_pass(trigger, event, ctx)
    {
        return true;
    }

    if event.effect.type_id == effect_type_id::REMOVEEFFECT {
        let eff_id = event.effect.id as u64;
        let eff_name = resolve(event.effect.name);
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
        event.source.position,
        event.target.position,
    ) && filters_match(trigger, ctx, (&event.source).into(), (&event.target).into())
}
