use crate::fight::{lifecycle, pvp, revives};
use crate::game_data::effect_id;
use crate::log::{CombatEvent, EntityKind};
use crate::session::Session;
use crate::signal::{Party, Signal};

use super::{check_all_players_dead, set_entity_death, track_event_entities};

pub fn handle_entity_lifecycle(event: &CombatEvent, cache: &mut Session, out: &mut Vec<Signal>) {
    if event.effect.id == effect_id::DEATH {
        // Already dead (e.g. a synthetic 0 HP death on an earlier event): no second EntityDeath signal
        let enc = cache.current_fight();
        let already_dead = match event.target.kind {
            EntityKind::Player => enc.roster.players.get(&event.target.id).is_some_and(|p| p.is_dead),
            EntityKind::Npc | EntityKind::Companion => enc.roster.npcs.get(&event.target.id).is_some_and(|n| n.is_dead),
            _ => false,
        };

        // Always update state (idempotent) so death_time gets the real death event's timestamp
        let local_player_id = cache.player.id;
        let enc = cache.current_fight_mut();
        set_entity_death(
            enc,
            event.target.id,
            &event.target.kind,
            event.timestamp,
            event.source.id,
        );
        if check_all_players_dead(enc) {
            lifecycle::revoke_victory_on_wipe(enc);
        }
        pvp::check_arena_round_outcome(enc, local_player_id);
        pvp::record_pvp_death(enc, event, local_player_id);

        if !already_dead {
            out.push(Signal::EntityDeath {
                entity: (&event.target).into(),
                killer_id: Some(event.source.id).filter(|id| *id != 0),
                timestamp: event.timestamp,
            });
        }
    } else if event.effect.id == effect_id::REVIVED {
        if event.source.id == cache.player.id {
            let enc = cache.current_fight_mut();
            revives::local_player_revived(enc, event.timestamp);
        }

        let enc = cache.current_fight_mut();
        // No revives after a definitive wipe: post-wipe UI revives must not reset is_dead
        if !enc.roster.all_players_dead {
            enc.roster.set_entity_alive(event.source.id, &event.source.kind);
            if check_all_players_dead(enc) {
                lifecycle::revoke_victory_on_wipe(enc);
            }
        }
        out.push(Signal::EntityRevived {
            entity: (&event.source).into(),
            timestamp: event.timestamp,
        });
    } else if revives::is_medcenter_revive(event, cache) {
        revives::record_medcenter_revive(event, cache);
    }
}

/// SWTOR sometimes fails to log deaths, particularly in 16-man content. An entity at 0 HP with a valid max HP gets a
/// synthetic `EntityDeath`; `is_dead` latches so later 0 HP events are no-ops.
pub fn handle_zero_hp_deaths(event: &CombatEvent, cache: &mut Session, out: &mut Vec<Signal>) {
    for entity in [&event.source, &event.target] {
        if entity.health.0 != 0 || entity.health.1 <= 0 {
            continue;
        }

        if entity.id == 0 {
            continue;
        }

        match entity.kind {
            EntityKind::Npc | EntityKind::Companion => {
                let enc = cache.current_fight_mut();
                let Some(npc) = enc.roster.npcs.get(&entity.id) else {
                    continue;
                };
                if npc.is_dead {
                    continue;
                }

                let dead = Party {
                    npc_id: npc.npc_id,
                    name: npc.name,
                    ..entity.into()
                };
                set_entity_death(enc, entity.id, &entity.kind, event.timestamp, 0);

                out.push(Signal::EntityDeath {
                    entity: dead,
                    killer_id: None,
                    timestamp: event.timestamp,
                });
            }
            EntityKind::Player => {
                let local_player_id = cache.player.id;
                let enc = cache.current_fight_mut();
                let Some(player) = enc.roster.players.get(&entity.id) else {
                    continue;
                };
                if player.is_dead {
                    continue;
                }

                let dead = Party {
                    npc_id: 0,
                    name: player.name,
                    ..entity.into()
                };
                set_entity_death(enc, entity.id, &entity.kind, event.timestamp, 0);
                if check_all_players_dead(enc) {
                    lifecycle::revoke_victory_on_wipe(enc);
                }
                pvp::check_arena_round_outcome(enc, local_player_id);

                out.push(Signal::EntityDeath {
                    entity: dead,
                    killer_id: None,
                    timestamp: event.timestamp,
                });
            }
            _ => {}
        }
    }
}

/// Per instance (log_id), so each spawn of an NPC type fires it.
pub fn handle_npc_first_seen(event: &CombatEvent, cache: &mut Session, out: &mut Vec<Signal>) {
    for entity in [&event.source, &event.target] {
        if entity.kind != EntityKind::Npc || entity.npc_id == 0 || entity.id == 0 {
            continue;
        }

        if cache.current_fight_mut().roster.seen_npc_instances.insert(entity.id) {
            cache.observe_npc(entity.id);
            // A corpse from the pull before
            if cache.current_fight().roster.prior_dead_npc_log_ids.contains(&entity.id) {
                continue;
            }
            out.push(Signal::NpcFirstSeen {
                entity: entity.into(),
                timestamp: event.timestamp,
            });
        }
    }
    // Ahead of boss detection, so a pull in the new instance starts its clock
    if let Some(run_started) = cache.instances.take_reset() {
        out.push(Signal::InstanceReset {
            run_started,
            timestamp: event.timestamp,
        });
    }
}

pub fn handle_target_changed(event: &CombatEvent, cache: &mut Session, out: &mut Vec<Signal>) {
    match event.effect.id {
        effect_id::TARGETSET => {
            out.push(Signal::TargetChanged {
                source: (&event.source).into(),
                target: (&event.target).into(),
                timestamp: event.timestamp,
            });
            let enc = cache.current_fight_mut();
            track_event_entities(enc, event);
            enc.roster.set_entity_target(event.source.id, event.target.id);
        }
        effect_id::TARGETCLEARED => {
            out.push(Signal::TargetCleared {
                source_id: event.source.id,
                timestamp: event.timestamp,
            });
            let enc = cache.current_fight_mut();
            track_event_entities(enc, event);
            enc.roster.clear_entity_target(event.source.id);
        }
        _ => {}
    }
}
