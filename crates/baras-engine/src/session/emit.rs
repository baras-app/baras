use crate::fight::roster::Roster;
use crate::game_data::{correct_apply_charges, effect_id, effect_type_id};
use crate::log::{CombatEvent, EntityKind};
use crate::session::Session;
use crate::signal::{Party, Signal};

pub fn emit_effect_signals(event: &CombatEvent, out: &mut Vec<Signal>) {
    match event.effect.type_id {
        effect_type_id::APPLYEFFECT => {
            if event.target_entity.entity_type == EntityKind::Empty {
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
            out.push(Signal::EffectApplied {
                effect_id: event.effect.effect_id,
                effect_name: event.effect.effect_name,
                action_id: event.action.action_id,
                action_name: event.action.name,
                source: (&event.source_entity).into(),
                target: (&event.target_entity).into(),
                timestamp: event.timestamp,
                charges,
            });
        }
        effect_type_id::REMOVEEFFECT => {
            if event.target_entity.entity_type == EntityKind::Empty {
                return;
            }
            out.push(Signal::EffectRemoved {
                effect_id: event.effect.effect_id,
                effect_name: event.effect.effect_name,
                action_id: event.action.action_id,
                action_name: event.action.name,
                source: (&event.source_entity).into(),
                target: (&event.target_entity).into(),
                timestamp: event.timestamp,
            });
        }
        effect_type_id::MODIFYCHARGES => {
            if event.target_entity.entity_type == EntityKind::Empty {
                return;
            }
            out.push(Signal::EffectChargesChanged {
                effect_id: event.effect.effect_id,
                effect_name: event.effect.effect_name,
                action_id: event.action.action_id,
                action_name: event.action.name,
                source: (&event.source_entity).into(),
                target: (&event.target_entity).into(),
                timestamp: event.timestamp,
                charges: event.details.charges as u8,
            });
        }
        effect_type_id::SPEND => {
            out.push(Signal::ResourceSpent {
                source: (&event.source_entity).into(),
                amount: event.details.resource_amount,
                timestamp: event.timestamp,
            });
        }
        _ => {}
    }
}

pub fn emit_action_signals(event: &CombatEvent, cache: &Session, out: &mut Vec<Signal>) {
    let eid = event.effect.effect_id;

    if eid == effect_id::ABILITYACTIVATE {
        let source = Party::from(&event.source_entity);
        let logged = Party::from(&event.target_entity);

        // SWTOR logs self (or 0) as the target for most AbilityActivate lines: use the caster's tracked target
        let target = if logged.id == 0 || logged.id == source.id {
            tracked_target(&cache.current_fight().roster, source.id).unwrap_or(source)
        } else {
            logged
        };

        out.push(Signal::AbilityActivated {
            ability_id: event.action.action_id,
            ability_name: event.action.name,
            source,
            target,
            timestamp: event.timestamp,
        });
    } else if matches!(
        eid,
        effect_id::FAILEDEFFECT | effect_id::ABILITYINTERRUPT | effect_id::ABILITYCANCEL
    ) && event.source_entity.entity_type == EntityKind::Npc
    {
        out.push(Signal::AbilityFailed {
            ability_id: event.action.action_id,
            source: (&event.source_entity).into(),
            timestamp: event.timestamp,
        });
    }
}

fn tracked_target(roster: &Roster, caster_id: i64) -> Option<Party> {
    let id = roster.get_current_target(caster_id)?;
    let player = roster.players.get(&id).map(|player| Party {
        id,
        npc_id: 0,
        entity_type: EntityKind::Player,
        name: player.name,
    });
    player.or_else(|| {
        roster.npcs.get(&id).map(|npc| Party {
            id,
            npc_id: npc.class_id,
            entity_type: npc.entity_type,
            name: npc.name,
        })
    })
}

pub fn emit_damage_signals(event: &CombatEvent, out: &mut Vec<Signal>) {
    if event.effect.type_id != effect_type_id::APPLYEFFECT || event.effect.effect_id != effect_id::DAMAGE {
        return;
    }

    // Environmental damage logs `[]` as source; it passes through with log_id 0 so triggers can match `source = {
    // selector = [0] }`
    if event.target_entity.entity_type == EntityKind::Empty {
        return;
    }

    out.push(Signal::DamageTaken {
        ability_id: event.action.action_id,
        ability_name: event.action.name,
        source: (&event.source_entity).into(),
        target: (&event.target_entity).into(),
        timestamp: event.timestamp,
        absorbed: event.details.damage_absorbed,
        defense_type_id: event.details.trigger_defense_type(),
        is_crit: event.details.is_crit,
    });
}

pub fn emit_healing_signals(event: &CombatEvent, out: &mut Vec<Signal>) {
    if event.effect.type_id != effect_type_id::APPLYEFFECT || event.effect.effect_id != effect_id::HEAL {
        return;
    }

    // Environmental `[]` sources pass through with log_id 0, as for damage
    if event.target_entity.entity_type == EntityKind::Empty {
        return;
    }

    out.push(Signal::HealingDone {
        ability_id: event.action.action_id,
        ability_name: event.action.name,
        source: (&event.source_entity).into(),
        target: (&event.target_entity).into(),
        is_crit: event.details.is_crit,
        timestamp: event.timestamp,
    });
}

pub fn emit_threat_signals(event: &CombatEvent, out: &mut Vec<Signal>) {
    if event.effect.type_id != effect_type_id::EVENT {
        return;
    }
    if event.effect.effect_id != effect_id::MODIFYTHREAT && event.effect.effect_id != effect_id::TAUNT {
        return;
    }

    if event.source_entity.entity_type == EntityKind::Empty || event.target_entity.entity_type == EntityKind::Empty {
        return;
    }

    out.push(Signal::ThreatModified {
        ability_id: event.action.action_id,
        ability_name: event.action.name,
        source: (&event.source_entity).into(),
        target: (&event.target_entity).into(),
        threat: event.details.threat,
        timestamp: event.timestamp,
    });
}
