use std::collections::HashSet;

use crate::combat_log::{CombatEvent, EntityType, Position};
use crate::context::IStr;
use crate::dsl::{EntityDefinition, EntitySelectorExt, Trigger, TriggerExt};
use crate::encounter::CombatEncounter;
use crate::game_data::effect_type_id;
use crate::signal_processor::GameSignal;

use super::matches_source_target_filters;

// ═══════════════════════════════════════════════════════════════════════════
// Filter Context (shared by all systems)
// ═══════════════════════════════════════════════════════════════════════════

/// Context for source/target filter evaluation (phases, counters, victory triggers).
pub struct FilterContext<'a> {
    pub entities: &'a [EntityDefinition],
    pub local_player_id: Option<i64>,
    pub current_target_id: Option<i64>,
    pub boss_entity_ids: &'a HashSet<i64>,
    pub entity_positions: std::sync::Arc<hashbrown::HashMap<i64, crate::combat_log::Position>>,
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

#[derive(Debug, Clone, Copy)]
pub struct Party {
    pub id: i64,
    pub entity_type: EntityType,
    pub name: IStr,
    pub npc_id: i64,
    /// `None` fails position constraints
    pub pos: Option<Position>,
}

// ═══════════════════════════════════════════════════════════════════════════
// Signal-based trigger evaluation
// ═══════════════════════════════════════════════════════════════════════════

/// Event-only (`check_event_trigger`) and timer triggers (`check_timer_trigger`) return false here.
pub fn check_signal_trigger(trigger: &Trigger, signals: &[GameSignal], filter_ctx: &FilterContext) -> bool {
    match trigger {
        // ─── Combat State ──────────────────────────────────────────────────
        Trigger::CombatStart => signals.iter().any(|s| matches!(s, GameSignal::CombatStarted { .. })),

        Trigger::CombatEnd => signals.iter().any(|s| matches!(s, GameSignal::CombatEnded { .. })),

        // ─── HP Thresholds ─────────────────────────────────────────────────
        Trigger::BossHpBelow { .. } => signals.iter().any(|s| {
            if let GameSignal::BossHpChanged {
                npc_id,
                entity_name,
                old_hp_percent,
                new_hp_percent,
                ..
            } = s
            {
                trigger.matches_boss_hp_below(
                    filter_ctx.entities,
                    *npc_id,
                    entity_name,
                    *old_hp_percent,
                    *new_hp_percent,
                )
            } else {
                false
            }
        }),

        Trigger::BossHpAbove { .. } => signals.iter().any(|s| {
            if let GameSignal::BossHpChanged {
                npc_id,
                entity_name,
                old_hp_percent,
                new_hp_percent,
                ..
            } = s
            {
                trigger.matches_boss_hp_above(
                    filter_ctx.entities,
                    *npc_id,
                    entity_name,
                    *old_hp_percent,
                    *new_hp_percent,
                )
            } else {
                false
            }
        }),

        // ─── Entity Lifecycle ──────────────────────────────────────────────
        Trigger::NpcAppears { .. } => signals.iter().any(|s| {
            if let GameSignal::NpcFirstSeen {
                entity_id,
                npc_id,
                entity_name,
                ..
            } = s
            {
                // The appearing NPC's position satisfies both source and target constraints
                let npc_pos = filter_ctx.position_of(*entity_id);
                trigger.matches_npc_appears(filter_ctx.entities, *npc_id, entity_name)
                    && crate::dsl::triggers::matches_position_constraints(
                        trigger.position_constraints(),
                        npc_pos,
                        npc_pos,
                    )
            } else {
                false
            }
        }),

        Trigger::EntityDeath { .. } => signals.iter().any(|s| {
            if let GameSignal::EntityDeath {
                entity_id,
                npc_id,
                entity_name,
                ..
            } = s
            {
                // The dying entity's position satisfies both source and target constraints
                let death_pos = filter_ctx.position_of(*entity_id);
                trigger.matches_entity_death(filter_ctx.entities, *npc_id, entity_name)
                    && crate::dsl::triggers::matches_position_constraints(
                        trigger.position_constraints(),
                        death_pos,
                        death_pos,
                    )
            } else {
                false
            }
        }),

        // ─── Phase Events ──────────────────────────────────────────────────
        Trigger::PhaseEntered { .. } => signals.iter().any(|s| {
            if let GameSignal::PhaseChanged { new_phase, .. } = s {
                trigger.matches_phase_entered(new_phase)
            } else {
                false
            }
        }),

        Trigger::PhaseEnded { .. } => signals.iter().any(|s| {
            matches!(s, GameSignal::PhaseEndTriggered { phase_id, .. }
                if trigger.matches_phase_ended(phase_id))
        }),

        Trigger::AnyPhaseChange => signals.iter().any(|s| matches!(s, GameSignal::PhaseChanged { .. })),

        // ─── Counter Events ────────────────────────────────────────────────
        Trigger::CounterReaches { .. } => signals.iter().any(|s| {
            if let GameSignal::CounterChanged {
                counter_id,
                old_value,
                new_value,
                ..
            } = s
            {
                trigger.matches_counter_reaches(counter_id, *old_value, *new_value)
            } else {
                false
            }
        }),

        Trigger::CounterChanges { .. } => signals.iter().any(|s| {
            if let GameSignal::CounterChanged { counter_id, .. } = s {
                trigger.matches_counter_changes(counter_id)
            } else {
                false
            }
        }),

        // ─── Damage/Healing (signal-based with source/target filters) ──────
        Trigger::DamageTaken { .. } | Trigger::DamageDealt { .. } => signals.iter().any(|s| {
            if let GameSignal::DamageTaken {
                ability_id,
                ability_name,
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                defense_type_id,
                ..
            } = s
            {
                let ability_name_str = crate::context::resolve(*ability_name);

                if !trigger.matches_damage_taken(*ability_id as u64, Some(ability_name_str), *defense_type_id) {
                    return false;
                }

                matches_source_target_filters(
                    trigger,
                    filter_ctx,
                    Party {
                        id: *source_id,
                        entity_type: *source_entity_type,
                        name: *source_name,
                        npc_id: *source_npc_id,
                        pos: filter_ctx.position_of(*source_id),
                    },
                    Party {
                        id: *target_id,
                        entity_type: *target_entity_type,
                        name: *target_name,
                        npc_id: *target_npc_id,
                        pos: filter_ctx.position_of(*target_id),
                    },
                )
            } else {
                false
            }
        }),

        Trigger::HealingTaken { .. } => signals.iter().any(|s| {
            if let GameSignal::HealingDone {
                ability_id,
                ability_name,
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                ..
            } = s
            {
                let ability_name_str = crate::context::resolve(*ability_name);

                if !trigger.matches_healing_taken(*ability_id as u64, Some(ability_name_str)) {
                    return false;
                }

                matches_source_target_filters(
                    trigger,
                    filter_ctx,
                    Party {
                        id: *source_id,
                        entity_type: *source_entity_type,
                        name: *source_name,
                        npc_id: *source_npc_id,
                        pos: filter_ctx.position_of(*source_id),
                    },
                    Party {
                        id: *target_id,
                        entity_type: *target_entity_type,
                        name: *target_name,
                        npc_id: *target_npc_id,
                        pos: filter_ctx.position_of(*target_id),
                    },
                )
            } else {
                false
            }
        }),

        // ─── Ability Cast (signal-based with resolved target) ──────────────
        Trigger::AbilityCast { .. } => signals.iter().any(|s| {
            if let GameSignal::AbilityActivated {
                ability_id,
                ability_name,
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                ..
            } = s
            {
                let ability_name_str = crate::context::resolve(*ability_name);

                if !trigger.matches_ability(*ability_id as u64, Some(ability_name_str)) {
                    return false;
                }

                matches_source_target_filters(
                    trigger,
                    filter_ctx,
                    Party {
                        id: *source_id,
                        entity_type: *source_entity_type,
                        name: *source_name,
                        npc_id: *source_npc_id,
                        pos: filter_ctx.position_of(*source_id),
                    },
                    Party {
                        id: *target_id,
                        entity_type: *target_entity_type,
                        name: *target_name,
                        npc_id: *target_npc_id,
                        pos: filter_ctx.position_of(*target_id),
                    },
                )
            } else {
                false
            }
        }),

        // ─── Threat Modified ───────────────────────────────────────────────
        Trigger::ThreatModified { .. } => signals.iter().any(|s| {
            if let GameSignal::ThreatModified {
                ability_id,
                ability_name,
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                threat,
                ..
            } = s
            {
                let ability_name_str = crate::context::resolve(*ability_name);
                if !trigger.matches_threat_modified(*ability_id as u64, Some(ability_name_str), *threat) {
                    return false;
                }
                matches_source_target_filters(
                    trigger,
                    filter_ctx,
                    Party {
                        id: *source_id,
                        entity_type: *source_entity_type,
                        name: *source_name,
                        npc_id: *source_npc_id,
                        pos: filter_ctx.position_of(*source_id),
                    },
                    Party {
                        id: *target_id,
                        entity_type: *target_entity_type,
                        name: *target_name,
                        npc_id: *target_npc_id,
                        pos: filter_ctx.position_of(*target_id),
                    },
                )
            } else {
                false
            }
        }),

        // ─── Timer triggers (handled by check_timer_trigger, not signals) ──
        Trigger::TimerExpires { .. } | Trigger::TimerStarted { .. } | Trigger::TimerCanceled { .. } => false,

        // ─── Event-based triggers (handled by check_event_trigger, not signals)
        Trigger::EffectApplied { .. } | Trigger::EffectRemoved { .. } | Trigger::TargetSet { .. } => false,

        // ─── Modifier-only triggers (handled by EffectTracker) ────────────
        Trigger::ChargesChanged { .. }
        | Trigger::SelfChargesChanged { .. }
        | Trigger::ResourceSpent { .. }
        | Trigger::HealingDealt { .. }
        | Trigger::KillingBlow => false,

        // ─── Not signal-based ──────────────────────────────────────────────
        Trigger::TimeElapsed { .. } | Trigger::Manual | Trigger::Never => false,

        // ─── Composition ───────────────────────────────────────────────────
        Trigger::AnyOf { conditions } => conditions.iter().any(|c| check_signal_trigger(c, signals, filter_ctx)),
    }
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
        let action_name = crate::context::resolve(event.action.name);
        if trigger.matches_ability(action_id, Some(action_name)) && check_event_filters(trigger, event, filter_ctx) {
            return true;
        }
    }

    if event.effect.type_id == crate::game_data::effect_type_id::APPLYEFFECT
        && event.effect.effect_id == crate::game_data::effect_id::DAMAGE
    {
        let action_id = event.action.action_id as u64;
        let action_name = crate::context::resolve(event.action.name);
        if trigger.matches_damage_taken(action_id, Some(action_name), event.details.trigger_defense_type())
            && check_event_filters(trigger, event, filter_ctx)
        {
            return true;
        }
    }

    if event.effect.type_id == effect_type_id::APPLYEFFECT {
        let eff_id = event.effect.effect_id as u64;
        let eff_name = crate::context::resolve(event.effect.effect_name);
        if trigger.matches_effect_applied(eff_id, Some(eff_name)) && check_event_filters(trigger, event, filter_ctx) {
            return true;
        }
    }

    if event.effect.type_id == effect_type_id::EVENT
        && (event.effect.effect_id == crate::game_data::effect_id::MODIFYTHREAT
            || event.effect.effect_id == crate::game_data::effect_id::TAUNT)
    {
        let action_id = event.action.action_id as u64;
        let action_name = crate::context::resolve(event.action.name);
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
                Some(crate::context::resolve(event.source_entity.name)),
            ))
        && check_event_filters(trigger, event, filter_ctx)
    {
        return true;
    }

    if event.effect.type_id == effect_type_id::REMOVEEFFECT {
        let eff_id = event.effect.effect_id as u64;
        let eff_name = crate::context::resolve(event.effect.effect_name);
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

    matches_source_target_filters(
        trigger,
        ctx,
        Party {
            id: event.source_entity.log_id,
            entity_type: event.source_entity.entity_type,
            name: event.source_entity.name,
            npc_id: event.source_entity.class_id,
            pos: event.source_entity.position,
        },
        Party {
            id: event.target_entity.log_id,
            entity_type: event.target_entity.entity_type,
            name: event.target_entity.name,
            npc_id: event.target_entity.class_id,
            pos: event.target_entity.position,
        },
    )
}

// ═══════════════════════════════════════════════════════════════════════════
// Timer-ID-based trigger evaluation
// ═══════════════════════════════════════════════════════════════════════════

pub(crate) fn check_timer_trigger(
    trigger: &Trigger,
    expired_timer_ids: &[String],
    started_timer_ids: &[String],
    canceled_timer_ids: &[String],
) -> bool {
    match trigger {
        Trigger::TimerExpires { timer_id } => expired_timer_ids.contains(timer_id),
        Trigger::TimerStarted { timer_id } => started_timer_ids.contains(timer_id),
        Trigger::TimerCanceled { timer_id } => canceled_timer_ids.contains(timer_id),
        Trigger::AnyOf { conditions } => conditions
            .iter()
            .any(|c| check_timer_trigger(c, expired_timer_ids, started_timer_ids, canceled_timer_ids)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat_log::LogParser;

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
