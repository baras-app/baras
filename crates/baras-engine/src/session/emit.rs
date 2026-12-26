use crate::fight::roster::Roster;
use crate::game_data::{correct_apply_charges, effect_id, effect_type_id};
use crate::log::{CombatEvent, EntityKind};
use crate::session::Session;
use crate::signal::{Party, Signal};

pub fn emit_effect_signals(event: &CombatEvent, out: &mut Vec<Signal>) {
    match event.effect.type_id {
        effect_type_id::APPLYEFFECT => {
            if event.target.kind == EntityKind::Empty {
                return;
            }
            let charges = if event.details.charges > 0 {
                Some(correct_apply_charges(event.effect.id, event.details.charges as u8))
            } else {
                None
            };
            out.push(Signal::EffectApplied {
                effect_id: event.effect.id,
                effect_name: event.effect.name,
                ability_id: event.ability.id,
                ability_name: event.ability.name,
                source: (&event.source).into(),
                target: (&event.target).into(),
                timestamp: event.timestamp,
                charges,
            });
        }
        effect_type_id::REMOVEEFFECT => {
            if event.target.kind == EntityKind::Empty {
                return;
            }
            out.push(Signal::EffectRemoved {
                effect_id: event.effect.id,
                effect_name: event.effect.name,
                ability_id: event.ability.id,
                ability_name: event.ability.name,
                source: (&event.source).into(),
                target: (&event.target).into(),
                timestamp: event.timestamp,
            });
        }
        effect_type_id::MODIFYCHARGES => {
            if event.target.kind == EntityKind::Empty {
                return;
            }
            out.push(Signal::EffectChargesChanged {
                effect_id: event.effect.id,
                effect_name: event.effect.name,
                ability_id: event.ability.id,
                ability_name: event.ability.name,
                source: (&event.source).into(),
                target: (&event.target).into(),
                timestamp: event.timestamp,
                charges: event.details.charges as u8,
            });
        }
        effect_type_id::SPEND => {
            out.push(Signal::ResourceSpent {
                source: (&event.source).into(),
                amount: event.details.resource_amount,
                timestamp: event.timestamp,
            });
        }
        _ => {}
    }
}

pub fn emit_action_signals(event: &CombatEvent, cache: &Session, out: &mut Vec<Signal>) {
    let eid = event.effect.id;

    if eid == effect_id::ABILITYACTIVATE {
        let source = Party::from(&event.source);
        let logged = Party::from(&event.target);

        // SWTOR logs self (or 0) as the target for most AbilityActivate lines: use the caster's tracked target
        let target = if logged.id == 0 || logged.id == source.id {
            tracked_target(&cache.current_fight().roster, source.id).unwrap_or(source)
        } else {
            logged
        };

        out.push(Signal::AbilityActivated {
            ability_id: event.ability.id,
            ability_name: event.ability.name,
            source,
            target,
            timestamp: event.timestamp,
        });
    } else if matches!(
        eid,
        effect_id::FAILEDEFFECT | effect_id::ABILITYINTERRUPT | effect_id::ABILITYCANCEL
    ) && matches!(event.source.kind, EntityKind::Npc | EntityKind::Player)
    {
        out.push(Signal::AbilityFailed {
            ability_id: event.ability.id,
            source: (&event.source).into(),
            timestamp: event.timestamp,
        });
    }
}

fn tracked_target(roster: &Roster, caster_id: i64) -> Option<Party> {
    let id = roster.get_current_target(caster_id)?;
    let player = roster.players.get(&id).map(|player| Party {
        id,
        npc_id: 0,
        kind: EntityKind::Player,
        name: player.name,
    });
    player.or_else(|| {
        roster.npcs.get(&id).map(|npc| Party {
            id,
            npc_id: npc.npc_id,
            kind: npc.kind,
            name: npc.name,
        })
    })
}

pub fn emit_damage_signals(event: &CombatEvent, out: &mut Vec<Signal>) {
    if event.effect.type_id != effect_type_id::APPLYEFFECT || event.effect.id != effect_id::DAMAGE {
        return;
    }

    // Environmental damage logs `[]` as source; it passes through with log_id 0 so triggers can match `source = {
    // selector = [0] }`
    if event.target.kind == EntityKind::Empty {
        return;
    }

    out.push(Signal::DamageTaken {
        ability_id: event.ability.id,
        ability_name: event.ability.name,
        source: (&event.source).into(),
        target: (&event.target).into(),
        timestamp: event.timestamp,
        absorbed: event.details.damage_absorbed,
        defense_type_id: event.details.trigger_defense_type(),
        is_crit: event.details.is_crit,
    });
}

pub fn emit_healing_signals(event: &CombatEvent, out: &mut Vec<Signal>) {
    if event.effect.type_id != effect_type_id::APPLYEFFECT || event.effect.id != effect_id::HEAL {
        return;
    }

    // Environmental `[]` sources pass through with log_id 0, as for damage
    if event.target.kind == EntityKind::Empty {
        return;
    }

    out.push(Signal::HealingDone {
        ability_id: event.ability.id,
        ability_name: event.ability.name,
        source: (&event.source).into(),
        target: (&event.target).into(),
        is_crit: event.details.is_crit,
        timestamp: event.timestamp,
    });
}

pub fn emit_threat_signals(event: &CombatEvent, out: &mut Vec<Signal>) {
    if event.effect.type_id != effect_type_id::EVENT {
        return;
    }
    if event.effect.id != effect_id::MODIFYTHREAT && event.effect.id != effect_id::TAUNT {
        return;
    }

    if event.source.kind == EntityKind::Empty || event.target.kind == EntityKind::Empty {
        return;
    }

    out.push(Signal::ThreatModified {
        ability_id: event.ability.id,
        ability_name: event.ability.name,
        source: (&event.source).into(),
        target: (&event.target).into(),
        threat: event.details.threat,
        timestamp: event.timestamp,
    });
}
