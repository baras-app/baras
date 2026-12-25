use std::collections::HashSet;

use crate::dsl::{EntityDefinition, Trigger, TriggerExt};
use crate::encounter::CombatEncounter;
use crate::intern::resolve;
use crate::signal::GameSignal;
use baras_types::Position;

use super::source_target::{in_position, matches_source_target_filters};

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

/// EffectRemoved matches only the effect being removed, never the action that removed it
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intern::empty_istr;
    use crate::signal::Party;

    fn fires(trigger: &str, signal: GameSignal) -> bool {
        let trigger: Trigger = toml::from_str(trigger).unwrap();
        let enc = CombatEncounter::new(0);
        check_signal_trigger(&trigger, &[signal], &FilterContext::of(&enc, None))
    }

    #[test]
    fn effect_removed_matches_removed_effect_only() {
        let removed = |id: u64| {
            let signal = GameSignal::EffectRemoved {
                effect_id: 7,
                effect_name: empty_istr(),
                action_id: 8,
                action_name: empty_istr(),
                source: Party::npc(1, 300),
                target: Party::npc(1, 300),
                timestamp: Default::default(),
            };
            fires(&format!("type = \"effect_removed\"\neffects = [{id}]"), signal)
        };

        assert!(removed(7));
        assert!(!removed(8), "must not match the action doing the removing");
    }

    #[test]
    fn target_set_without_a_selector_means_anyone() {
        let targeted = |fields: &str| {
            let signal = GameSignal::TargetChanged {
                source: Party::player(1),
                target: Party::npc(2, 300),
                timestamp: Default::default(),
            };
            fires(&format!("type = \"target_set\"\n{fields}"), signal)
        };

        assert!(targeted("target = { selector = [300] }"));
        assert!(!targeted("target = { selector = [301] }"));
        assert!(!targeted("selector = [300]"));
    }
}
