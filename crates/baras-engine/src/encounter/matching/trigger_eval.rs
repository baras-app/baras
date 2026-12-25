use std::collections::HashSet;

use crate::dsl::{EntityDefinition, EntitySelectorExt, Trigger, TriggerExt};
use crate::encounter::CombatEncounter;
use crate::game_data::effect_type_id;
use crate::intern::resolve;
use crate::log::CombatEvent;
use crate::signal::GameSignal;
use baras_types::Position;

use super::source_target::{filters_match, in_position, matches_source_target_filters};

// ═══════════════════════════════════════════════════════════════════════════
// Filter Context (shared by all systems)
// ═══════════════════════════════════════════════════════════════════════════

/// Context for source/target filter evaluation (phases, counters, victory triggers).
pub struct FilterContext<'a> {
    pub entities: &'a [EntityDefinition],
    pub local_player_id: Option<i64>,
    pub current_target_id: Option<i64>,
    pub boss_entity_ids: &'a HashSet<i64>,
    pub entity_positions: std::sync::Arc<hashbrown::HashMap<i64, baras_types::Position>>,
    pub pvp_factions: Option<std::sync::Arc<crate::encounter::PvpFactionMap>>,
}

impl<'a> FilterContext<'a> {
    pub fn of(enc: &'a CombatEncounter, local_player_id: Option<i64>) -> Self {
        Self {
            // get(): the index can be stale after boss definitions reload
            entities: enc
                .active_boss_idx()
                .and_then(|idx| enc.boss_definitions().get(idx))
                .map_or(&[], |def| def.entities.as_slice()),
            local_player_id,
            current_target_id: local_player_id.and_then(|id| enc.roster.local_player_target_id(id)),
            boss_entity_ids: enc.roster.boss_ids(),
            entity_positions: enc.roster.entity_positions(),
            pvp_factions: enc.pvp_faction_share(),
        }
    }

    pub(crate) fn position_of(&self, entity_id: i64) -> Option<Position> {
        self.entity_positions.get(&entity_id).copied()
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Signal-based trigger evaluation
// ═══════════════════════════════════════════════════════════════════════════

/// Whether any of the signals fires the trigger
pub fn check_signal_trigger(trigger: &Trigger, signals: &[GameSignal], ctx: &FilterContext) -> bool {
    signals.iter().any(|signal| signal_fires(trigger, signal, ctx))
}

fn signal_fires(trigger: &Trigger, signal: &GameSignal, ctx: &FilterContext) -> bool {
    use GameSignal as S;

    // Per branch, so each keeps its own filters
    if let Trigger::AnyOf { conditions } = trigger {
        return conditions.iter().any(|c| signal_fires(c, signal, ctx));
    }
    let what_happened = match (trigger, signal) {
        (Trigger::CombatStart, S::CombatStarted { .. })
        | (Trigger::CombatEnd, S::CombatEnded { .. })
        | (Trigger::AnyPhaseChange, S::PhaseChanged { .. }) => true,

        // ─── The boss, NPCs ────────────────────────────────────────────────
        (
            Trigger::BossHpBelow { .. },
            S::BossHpChanged {
                entity,
                old_hp_percent,
                new_hp_percent,
                ..
            },
        ) => trigger.matches_boss_hp_below(
            ctx.entities,
            entity.npc_id,
            entity.name(),
            *old_hp_percent,
            *new_hp_percent,
        ),
        (
            Trigger::BossHpAbove { .. },
            S::BossHpChanged {
                entity,
                old_hp_percent,
                new_hp_percent,
                ..
            },
        ) => trigger.matches_boss_hp_above(
            ctx.entities,
            entity.npc_id,
            entity.name(),
            *old_hp_percent,
            *new_hp_percent,
        ),
        // The one NPC's position answers both source and target constraints
        (Trigger::NpcAppears { .. }, S::NpcFirstSeen { entity, .. }) => {
            trigger.matches_npc_appears(ctx.entities, entity.npc_id, entity.name())
                && in_position(trigger, ctx, entity.id, entity.id)
        }
        (Trigger::EntityDeath { .. }, S::EntityDeath { entity, .. }) => {
            trigger.matches_entity_death(ctx.entities, entity.npc_id, entity.name())
                && in_position(trigger, ctx, entity.id, entity.id)
        }

        // ─── Phases, counters, timers ──────────────────────────────────────
        (Trigger::PhaseEntered { .. }, S::PhaseChanged { new_phase, .. }) => trigger.matches_phase_entered(new_phase),
        (Trigger::PhaseEnded { .. }, S::PhaseEndTriggered { phase_id, .. }) => trigger.matches_phase_ended(phase_id),
        (
            Trigger::CounterReaches { .. },
            S::CounterChanged {
                counter_id,
                old_value,
                new_value,
                ..
            },
        ) => trigger.matches_counter_reaches(counter_id, *old_value, *new_value),
        (Trigger::CounterChanges { .. }, S::CounterChanged { counter_id, .. }) => {
            trigger.matches_counter_changes(counter_id)
        }
        (Trigger::TimerExpires { .. }, S::TimerExpired { timer_id, .. }) => trigger.matches_timer_expires(timer_id),
        (Trigger::TimerStarted { .. }, S::TimerStarted { timer_id, .. }) => trigger.matches_timer_started(timer_id),
        (Trigger::TimerCanceled { .. }, S::TimerCanceled { timer_id, .. }) => trigger.matches_timer_canceled(timer_id),

        // ─── Between a source and a target ─────────────────────────────────
        (
            Trigger::AbilityCast { .. },
            S::AbilityActivated {
                ability_id,
                ability_name,
                ..
            },
        ) => trigger.matches_ability(*ability_id as u64, Some(resolve(*ability_name))),
        (
            Trigger::EffectApplied { .. },
            S::EffectApplied {
                effect_id, effect_name, ..
            },
        ) => trigger.matches_effect_applied(*effect_id as u64, Some(resolve(*effect_name))),
        (
            Trigger::EffectRemoved { .. },
            S::EffectRemoved {
                effect_id, effect_name, ..
            },
        ) => trigger.matches_effect_removed(*effect_id as u64, Some(resolve(*effect_name))),
        (Trigger::TargetSet { .. }, S::TargetChanged { source, .. }) => {
            trigger.matches_target_set(ctx.entities, source.npc_id, Some(source.name()))
        }
        (
            Trigger::DamageTaken { .. } | Trigger::DamageDealt { .. },
            S::DamageTaken {
                ability_id,
                ability_name,
                defense_type_id,
                ..
            },
        ) => trigger.matches_damage_taken(*ability_id as u64, Some(resolve(*ability_name)), *defense_type_id),
        (
            Trigger::HealingTaken { .. },
            S::HealingDone {
                ability_id,
                ability_name,
                ..
            },
        ) => trigger.matches_healing_taken(*ability_id as u64, Some(resolve(*ability_name))),
        (
            Trigger::ThreatModified { .. },
            S::ThreatModified {
                ability_id,
                ability_name,
                threat,
                ..
            },
        ) => trigger.matches_threat_modified(*ability_id as u64, Some(resolve(*ability_name)), *threat),

        // Combat time, and what only effect modifiers know
        _ => false,
    };
    what_happened
        && signal
            .parties()
            .is_none_or(|(source, target)| matches_source_target_filters(trigger, ctx, source, target))
}

/// For a line being read, with all of its signals. The raw line is asked too: it has the target as logged, where a
/// signal has the caster's tracked one.
pub(crate) fn check_line_trigger(
    trigger: &Trigger,
    event: &CombatEvent,
    signals: &[GameSignal],
    ctx: &FilterContext,
) -> bool {
    if check_signal_trigger(trigger, signals, ctx) {
        return true;
    }
    let by_line = check_event_trigger(trigger, event, Some(ctx));
    #[cfg(test)]
    if by_line {
        super::line_only_tests::note(trigger, event, ctx);
    }
    by_line
}

// ═══════════════════════════════════════════════════════════════════════════
// Event-based trigger evaluation
// ═══════════════════════════════════════════════════════════════════════════

/// EffectRemoved matches only the effect being removed, never the action that removed it, so phases/counters/victory
/// agree with the signal-based timer path.
pub fn check_event_trigger(trigger: &Trigger, event: &CombatEvent, filter_ctx: Option<&FilterContext>) -> bool {
    // AnyOf first: the matches_* methods recurse into AnyOf for IDs, but check_event_filters would use AnyOf's own
    // (empty) filters and bypass inner source/target constraints.
    if let Trigger::AnyOf { conditions } = trigger {
        return conditions.iter().any(|c| check_event_trigger(c, event, filter_ctx));
    }

    // SWTOR logs self as target for most ability activations, so target filtering is unreliable here
    if event.effect.effect_id == crate::game_data::effect_id::ABILITYACTIVATE {
        let action_id = event.action.action_id as u64;
        let action_name = crate::intern::resolve(event.action.name);
        if trigger.matches_ability(action_id, Some(action_name)) && check_event_filters(trigger, event, filter_ctx) {
            return true;
        }
    }

    if event.effect.type_id == crate::game_data::effect_type_id::APPLYEFFECT
        && event.effect.effect_id == crate::game_data::effect_id::DAMAGE
    {
        let action_id = event.action.action_id as u64;
        let action_name = crate::intern::resolve(event.action.name);
        if trigger.matches_damage_taken(action_id, Some(action_name), event.details.trigger_defense_type())
            && check_event_filters(trigger, event, filter_ctx)
        {
            return true;
        }
    }

    if event.effect.type_id == effect_type_id::APPLYEFFECT {
        let eff_id = event.effect.effect_id as u64;
        let eff_name = crate::intern::resolve(event.effect.effect_name);
        if trigger.matches_effect_applied(eff_id, Some(eff_name)) && check_event_filters(trigger, event, filter_ctx) {
            return true;
        }
    }

    if event.effect.type_id == effect_type_id::EVENT
        && (event.effect.effect_id == crate::game_data::effect_id::MODIFYTHREAT
            || event.effect.effect_id == crate::game_data::effect_id::TAUNT)
    {
        let action_id = event.action.action_id as u64;
        let action_name = crate::intern::resolve(event.action.name);
        if trigger.matches_threat_modified(action_id, Some(action_name), event.details.threat)
            && check_event_filters(trigger, event, filter_ctx)
        {
            return true;
        }
    }

    if event.effect.effect_id == crate::game_data::effect_id::TARGETSET
        && let Trigger::TargetSet { selector, .. } = trigger
        // Unlike in timers, an empty selector means any source
        && (selector.is_empty()
            || selector.matches_with_roster(
                filter_ctx.map_or(&[], |ctx| ctx.entities),
                event.source_entity.class_id,
                Some(crate::intern::resolve(event.source_entity.name)),
            ))
        && check_event_filters(trigger, event, filter_ctx)
    {
        return true;
    }

    if event.effect.type_id == effect_type_id::REMOVEEFFECT {
        let eff_id = event.effect.effect_id as u64;
        let eff_name = crate::intern::resolve(event.effect.effect_name);
        if trigger.matches_effect_removed(eff_id, Some(eff_name)) && check_event_filters(trigger, event, filter_ctx) {
            return true;
        }
    }

    false
}

/// Passes when no filter context is available.
fn check_event_filters(trigger: &Trigger, event: &CombatEvent, filter_ctx: Option<&FilterContext>) -> bool {
    // Position constraints read straight off the event, even without a filter context
    if !crate::dsl::triggers::matches_position_constraints(
        trigger.position_constraints(),
        event.source_entity.position,
        event.target_entity.position,
    ) {
        return false;
    }

    let Some(ctx) = filter_ctx else {
        return true;
    };

    filters_match(
        trigger,
        ctx,
        (&event.source_entity).into(),
        (&event.target_entity).into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::LogParser;

    // Real Dxun line: the "Dying Light" action removes the "Surging Flame" effect.
    const REMOVE_LINE: &str = "[00:00:20.292] [The Ultimate Hunter {4381150109761536}:25340001190499|(56.40,227.46,35.07,-185.82)|(105540/10553973)] [=] [Dying Light {4381085685252096}] [RemoveEffect {836045448945478}: Surging Flame {4381085685252434}]";
    const DYING_LIGHT_ACTION: u64 = 4381085685252096;
    const SURGING_FLAME_EFFECT: u64 = 4381085685252434;

    fn parse(line: &str) -> CombatEvent {
        LogParser::new(chrono::Local::now().naive_local())
            .parse_line(1, line)
            .expect("line should parse")
    }

    fn effect_removed(id: u64) -> Trigger {
        toml::from_str(&format!("type = \"effect_removed\"\neffects = [{id}]")).unwrap()
    }

    #[test]
    fn effect_removed_matches_removed_effect_only() {
        let event = parse(REMOVE_LINE);

        assert!(
            check_event_trigger(&effect_removed(SURGING_FLAME_EFFECT), &event, None),
            "should match the effect being removed"
        );
        assert!(
            !check_event_trigger(&effect_removed(DYING_LIGHT_ACTION), &event, None),
            "must not match the action doing the removing"
        );
    }

    #[test]
    fn target_set_checks_the_selector() {
        let event = parse(
            "[00:00:20.292] [The Ultimate Hunter {4381150109761536}:25340001190499|(56.40,227.46,35.07,-185.82)|(105540/10553973)] [@Test#689000000000001|(1.00,2.00,3.00,4.00)|(100/100)] [] [Event {836045448945472}: TargetSet {836045448953668}]",
        );
        let fires = |selector: &str| {
            let trigger: Trigger = toml::from_str(&format!("type = \"target_set\"\nselector = {selector}")).unwrap();
            check_event_trigger(&trigger, &event, None)
        };

        assert!(fires("[4381150109761536]"));
        assert!(!fires("[1]"));
        assert!(fires("[]"));
    }
}
