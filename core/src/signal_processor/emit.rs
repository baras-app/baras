use crate::combat_log::{CombatEvent, EntityType};
use crate::game_data::{correct_apply_charges, effect_id, effect_type_id};
use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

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

pub fn emit_action_signals(event: &CombatEvent, cache: &SessionCache, out: &mut Vec<GameSignal>) {
    let eid = event.effect.effect_id;

    if eid == effect_id::ABILITYACTIVATE {
        let source_id = event.source_entity.log_id;
        let raw_target_id = event.target_entity.log_id;

        // SWTOR logs self (or 0) as the target for most AbilityActivate lines: use the caster's tracked target
        let is_self_or_empty = raw_target_id == 0 || raw_target_id == source_id;
        let (target_id, target_entity_type, target_name, target_npc_id) = if is_self_or_empty {
            let enc = cache.current_encounter();
            if let Some(resolved_id) = enc.roster.get_current_target(source_id) {
                if let Some(player) = enc.roster.players.get(&resolved_id) {
                    (resolved_id, EntityType::Player, player.name, 0)
                } else if let Some(npc) = enc.roster.npcs.get(&resolved_id) {
                    (resolved_id, npc.entity_type, npc.name, npc.class_id)
                } else {
                    (
                        source_id,
                        event.source_entity.entity_type,
                        event.source_entity.name,
                        event.source_entity.class_id,
                    )
                }
            } else {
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

pub fn emit_damage_signals(event: &CombatEvent, out: &mut Vec<GameSignal>) {
    if event.effect.type_id != effect_type_id::APPLYEFFECT || event.effect.effect_id != effect_id::DAMAGE {
        return;
    }

    // Environmental damage logs `[]` as source; it passes through with log_id 0 so triggers can match `source = {
    // selector = [0] }`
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

pub fn emit_healing_signals(event: &CombatEvent, out: &mut Vec<GameSignal>) {
    if event.effect.type_id != effect_type_id::APPLYEFFECT || event.effect.effect_id != effect_id::HEAL {
        return;
    }

    // Environmental `[]` sources pass through with log_id 0, as for damage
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

pub fn emit_threat_signals(event: &CombatEvent, out: &mut Vec<GameSignal>) {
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
