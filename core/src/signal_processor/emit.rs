//! CombatEvent to GameSignal conversion (no state changes)

use crate::combat_log::{CombatEvent, EntityType};
use crate::game_data::{correct_apply_charges, effect_id, effect_type_id};
use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

/// Emit signals for effect application/removal/charge changes.
/// Pure transformation - no encounter state modification.
pub fn emit_effect_signals(event: &CombatEvent, out: &mut Vec<GameSignal>) {
    match event.effect.type_id {
        effect_type_id::APPLYEFFECT => {
            if event.target_entity.entity_type == EntityType::Empty {
                return;
            }
            let charges = if event.details.charges > 0 {
                Some(correct_apply_charges(
                    event.effect.effect_id,
                    event.details.charges as u8,
                ))
            } else {
                None
            };
            out.push(GameSignal::EffectApplied {
                effect_id: event.effect.effect_id,
                effect_name: event.effect.effect_name,
                action_id: event.action.action_id,
                action_name: event.action.name,
                source_id: event.source_entity.log_id,
                source_name: event.source_entity.name,
                source_entity_type: event.source_entity.entity_type,
                source_npc_id: event.source_entity.class_id,
                target_id: event.target_entity.log_id,
                target_name: event.target_entity.name,
                target_entity_type: event.target_entity.entity_type,
                target_npc_id: event.target_entity.class_id,
                timestamp: event.timestamp,
                charges,
            });
        }
        effect_type_id::REMOVEEFFECT => {
            if event.target_entity.entity_type == EntityType::Empty {
                return;
            }
            out.push(GameSignal::EffectRemoved {
                effect_id: event.effect.effect_id,
                effect_name: event.effect.effect_name,
                action_id: event.action.action_id,
                action_name: event.action.name,
                source_id: event.source_entity.log_id,
                source_entity_type: event.source_entity.entity_type,
                source_name: event.source_entity.name,
                source_npc_id: event.source_entity.class_id,
                target_id: event.target_entity.log_id,
                target_entity_type: event.target_entity.entity_type,
                target_name: event.target_entity.name,
                target_npc_id: event.target_entity.class_id,
                timestamp: event.timestamp,
            });
        }
        effect_type_id::MODIFYCHARGES => {
            if event.target_entity.entity_type == EntityType::Empty {
                return;
            }
            out.push(GameSignal::EffectChargesChanged {
                effect_id: event.effect.effect_id,
                effect_name: event.effect.effect_name,
                action_id: event.action.action_id,
                action_name: event.action.name,
                source_id: event.source_entity.log_id,
                source_entity_type: event.source_entity.entity_type,
                source_name: event.source_entity.name,
                source_npc_id: event.source_entity.class_id,
                target_id: event.target_entity.log_id,
                target_entity_type: event.target_entity.entity_type,
                target_name: event.target_entity.name,
                target_npc_id: event.target_entity.class_id,
                timestamp: event.timestamp,
                charges: event.details.charges as u8,
            });
        }
        effect_type_id::SPEND => {
            out.push(GameSignal::ResourceSpent {
                source_id: event.source_entity.log_id,
                source_entity_type: event.source_entity.entity_type,
                amount: event.details.resource_amount,
                timestamp: event.timestamp,
            });
        }
        _ => {}
    }
}

/// Emit signals for ability activations and target changes.
/// Resolves the actual target from encounter state when the combat log
/// reports self-targeting (which SWTOR does for most AbilityActivate events).
pub fn emit_action_signals(event: &CombatEvent, cache: &SessionCache, out: &mut Vec<GameSignal>) {
    let eid = event.effect.effect_id;

    // Ability activation
    if eid == effect_id::ABILITYACTIVATE {
        let source_id = event.source_entity.log_id;
        let raw_target_id = event.target_entity.log_id;

        // Resolve actual target: SWTOR reports self as target for most abilities.
        // When target == source or target == 0, look up the caster's real target
        // from the encounter's tracked target state.
        let is_self_or_empty = raw_target_id == 0 || raw_target_id == source_id;
        let (target_id, target_entity_type, target_name, target_npc_id) = if is_self_or_empty {
            if let Some(resolved_id) = cache
                .current_encounter()
                .and_then(|e| e.roster.get_current_target(source_id))
            {
                let enc = cache.current_encounter().unwrap();
                if let Some(player) = enc.roster.players.get(&resolved_id) {
                    (resolved_id, EntityType::Player, player.name, 0)
                } else if let Some(npc) = enc.roster.npcs.get(&resolved_id) {
                    (resolved_id, npc.entity_type, npc.name, npc.class_id)
                } else {
                    // Target exists but not in our roster — use source info as fallback
                    (
                        source_id,
                        event.source_entity.entity_type,
                        event.source_entity.name,
                        event.source_entity.class_id,
                    )
                }
            } else {
                // No encounter or no target tracked — default to self
                (
                    source_id,
                    event.source_entity.entity_type,
                    event.source_entity.name,
                    event.source_entity.class_id,
                )
            }
        } else {
            (
                raw_target_id,
                event.target_entity.entity_type,
                event.target_entity.name,
                event.target_entity.class_id,
            )
        };

        out.push(GameSignal::AbilityActivated {
            ability_id: event.action.action_id,
            ability_name: event.action.name,
            source_id,
            source_entity_type: event.source_entity.entity_type,
            source_name: event.source_entity.name,
            source_npc_id: event.source_entity.class_id,
            target_id,
            target_entity_type,
            target_name,
            target_npc_id,
            timestamp: event.timestamp,
        });
    } else if matches!(
        eid,
        effect_id::FAILEDEFFECT | effect_id::ABILITYINTERRUPT | effect_id::ABILITYCANCEL
    ) && event.source_entity.entity_type == EntityType::Npc
    {
        out.push(GameSignal::AbilityFailed {
            ability_id: event.action.action_id,
            source_id: event.source_entity.log_id,
            source_npc_id: event.source_entity.class_id,
            timestamp: event.timestamp,
        });
    }
}

/// Emit signals for damage events (tank buster detection, raid-wide damage, etc.).
/// Pure transformation - no encounter state modification.
pub fn emit_damage_signals(event: &CombatEvent, out: &mut Vec<GameSignal>) {
    // Only emit for damage during APPLYEFFECT
    if event.effect.type_id != effect_type_id::APPLYEFFECT || event.effect.effect_id != effect_id::DAMAGE {
        return;
    }

    // Require a target. The source may be Empty (environmental damage logs
    // `[]` as source); it passes through with log_id/class_id 0 so triggers
    // can match it with `source = { selector = [0] }`, mirroring the
    // raw-event path used by phases and victory triggers.
    if event.target_entity.entity_type == EntityType::Empty {
        return;
    }

    out.push(GameSignal::DamageTaken {
        ability_id: event.action.action_id,
        ability_name: event.action.name,
        source_id: event.source_entity.log_id,
        source_entity_type: event.source_entity.entity_type,
        source_name: event.source_entity.name,
        source_npc_id: event.source_entity.class_id,
        target_id: event.target_entity.log_id,
        target_entity_type: event.target_entity.entity_type,
        target_name: event.target_entity.name,
        target_npc_id: event.target_entity.class_id,
        timestamp: event.timestamp,
        absorbed: event.details.dmg_absorbed,
        defense_type_id: event.details.trigger_defense_type(),
        is_crit: event.details.is_crit,
    });
}

/// Emit signals for healing events (for effect refresh on heal completion).
/// Pure transformation - no encounter state modification.
pub fn emit_healing_signals(event: &CombatEvent, out: &mut Vec<GameSignal>) {
    // Only emit for heals during APPLYEFFECT
    if event.effect.type_id != effect_type_id::APPLYEFFECT || event.effect.effect_id != effect_id::HEAL {
        return;
    }

    // Require a target. The source may be Empty (environmental damage logs
    // `[]` as source); it passes through with log_id/class_id 0 so triggers
    // can match it with `source = { selector = [0] }`, mirroring the
    // raw-event path used by phases and victory triggers.
    if event.target_entity.entity_type == EntityType::Empty {
        return;
    }

    out.push(GameSignal::HealingDone {
        ability_id: event.action.action_id,
        ability_name: event.action.name,
        source_id: event.source_entity.log_id,
        source_entity_type: event.source_entity.entity_type,
        source_name: event.source_entity.name,
        source_npc_id: event.source_entity.class_id,
        target_id: event.target_entity.log_id,
        target_entity_type: event.target_entity.entity_type,
        target_name: event.target_entity.name,
        target_npc_id: event.target_entity.class_id,
        is_crit: event.details.is_crit,
        timestamp: event.timestamp,
    });
}

/// Emit signals for threat modification events (MODIFYTHREAT and TAUNT).
/// Pure transformation - no encounter state modification.
pub fn emit_threat_signals(event: &CombatEvent, out: &mut Vec<GameSignal>) {
    // MODIFYTHREAT and TAUNT are EVENT type events distinguished by effect_id
    if event.effect.type_id != effect_type_id::EVENT {
        return;
    }
    if event.effect.effect_id != effect_id::MODIFYTHREAT && event.effect.effect_id != effect_id::TAUNT {
        return;
    }

    if event.source_entity.entity_type == EntityType::Empty || event.target_entity.entity_type == EntityType::Empty {
        return;
    }

    out.push(GameSignal::ThreatModified {
        ability_id: event.action.action_id,
        ability_name: event.action.name,
        source_id: event.source_entity.log_id,
        source_entity_type: event.source_entity.entity_type,
        source_name: event.source_entity.name,
        source_npc_id: event.source_entity.class_id,
        target_id: event.target_entity.log_id,
        target_entity_type: event.target_entity.entity_type,
        target_name: event.target_entity.name,
        target_npc_id: event.target_entity.class_id,
        threat: event.details.threat,
        timestamp: event.timestamp,
    });
}
