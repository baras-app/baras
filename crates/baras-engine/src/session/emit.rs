use crate::encounter::roster::Roster;
use crate::game_data::{correct_apply_charges, effect_id, effect_type_id};
use crate::log::{CombatEvent, EntityType};
use crate::session::SessionCache;
use crate::signal::{GameSignal, Party};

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
                source: (&event.source_entity).into(),
                target: (&event.target_entity).into(),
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
                source: (&event.source_entity).into(),
                target: (&event.target_entity).into(),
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
                source: (&event.source_entity).into(),
                target: (&event.target_entity).into(),
                timestamp: event.timestamp,
                charges: event.details.charges as u8,
            });
        }
        effect_type_id::SPEND => {
            out.push(GameSignal::ResourceSpent {
                source: (&event.source_entity).into(),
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
        let source = Party::from(&event.source_entity);
        let logged = Party::from(&event.target_entity);

        // SWTOR logs self (or 0) as the target for most AbilityActivate lines: use the caster's tracked target
        let target = if logged.id == 0 || logged.id == source.id {
            tracked_target(&cache.current_encounter().roster, source.id).unwrap_or(source)
        } else {
            logged
        };

        out.push(GameSignal::AbilityActivated {
            ability_id: event.action.action_id,
            ability_name: event.action.name,
            source,
            target,
            timestamp: event.timestamp,
        });
    } else if matches!(
        eid,
        effect_id::FAILEDEFFECT | effect_id::ABILITYINTERRUPT | effect_id::ABILITYCANCEL
    ) && event.source_entity.entity_type == EntityType::Npc
    {
        out.push(GameSignal::AbilityFailed {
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
        entity_type: EntityType::Player,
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
        source: (&event.source_entity).into(),
        target: (&event.target_entity).into(),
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
        source: (&event.source_entity).into(),
        target: (&event.target_entity).into(),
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
        source: (&event.source_entity).into(),
        target: (&event.target_entity).into(),
        threat: event.details.threat,
        timestamp: event.timestamp,
    });
}
