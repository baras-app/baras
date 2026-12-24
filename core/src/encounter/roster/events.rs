use crate::combat_log::{CombatEvent, EntityType};
use crate::context::resolve;
use crate::encounter::{lifecycle, pvp, revives};
use crate::game_data::effect_id;
use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

use super::{check_all_players_dead, set_entity_death, track_event_entities};

pub fn handle_entity_lifecycle(event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
    if event.effect.effect_id == effect_id::DEATH {
        // Already dead (e.g. a synthetic 0 HP death on an earlier event): no second EntityDeath signal
        let enc = cache.current_encounter();
        let already_dead = match event.target_entity.entity_type {
            EntityType::Player => enc
                .roster
                .players
                .get(&event.target_entity.log_id)
                .is_some_and(|p| p.is_dead),
            EntityType::Npc | EntityType::Companion => enc
                .roster
                .npcs
                .get(&event.target_entity.log_id)
                .is_some_and(|n| n.is_dead),
            _ => false,
        };

        // Always update state (idempotent) so death_time gets the real death event's timestamp
        let local_player_id = cache.player.id;
        let enc = cache.current_encounter_mut();
        set_entity_death(
            enc,
            event.target_entity.log_id,
            &event.target_entity.entity_type,
            event.timestamp,
            event.source_entity.log_id,
        );
        if check_all_players_dead(enc) {
            lifecycle::revoke_victory_on_wipe(enc);
        }
        pvp::check_arena_round_outcome(enc, local_player_id);
        pvp::record_pvp_death(enc, event, local_player_id);

        if !already_dead {
            out.push(GameSignal::EntityDeath {
                entity_id: event.target_entity.log_id,
                entity_type: event.target_entity.entity_type,
                npc_id: event.target_entity.class_id,
                entity_name: resolve(event.target_entity.name).to_string(),
                killer_id: event.source_entity.log_id,
                timestamp: event.timestamp,
            });
        }
    } else if event.effect.effect_id == effect_id::REVIVED {
        if event.source_entity.log_id == cache.player.id {
            let enc = cache.current_encounter_mut();
            revives::local_player_revived(enc, event.timestamp);
        }

        let enc = cache.current_encounter_mut();
        // No revives after a definitive wipe: post-wipe UI revives must not reset is_dead
        if !enc.roster.all_players_dead {
            enc.roster
                .set_entity_alive(event.source_entity.log_id, &event.source_entity.entity_type);
            if check_all_players_dead(enc) {
                lifecycle::revoke_victory_on_wipe(enc);
            }
        }
        out.push(GameSignal::EntityRevived {
            entity_id: event.source_entity.log_id,
            entity_type: event.source_entity.entity_type,
            npc_id: event.source_entity.class_id,
            timestamp: event.timestamp,
        });
    } else if revives::is_medcenter_revive(event, cache) {
        revives::record_medcenter_revive(event, cache);
    }
}

/// SWTOR sometimes fails to log deaths, particularly in 16-man content. An entity at 0 HP with a valid max HP gets a
/// synthetic `EntityDeath`; `is_dead` latches so later 0 HP events are no-ops.
pub fn handle_zero_hp_deaths(event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
    for entity in [&event.source_entity, &event.target_entity] {
        if entity.health.0 != 0 || entity.health.1 <= 0 {
            continue;
        }

        if entity.log_id == 0 {
            continue;
        }

        match entity.entity_type {
            EntityType::Npc | EntityType::Companion => {
                let enc = cache.current_encounter_mut();
                let Some(npc) = enc.roster.npcs.get(&entity.log_id) else {
                    continue;
                };
                if npc.is_dead {
                    continue;
                }

                let npc_id = npc.class_id;
                let entity_name = resolve(npc.name).to_string();

                set_entity_death(enc, entity.log_id, &entity.entity_type, event.timestamp, 0);

                out.push(GameSignal::EntityDeath {
                    entity_id: entity.log_id,
                    entity_type: entity.entity_type,
                    npc_id,
                    entity_name,
                    killer_id: 0,
                    timestamp: event.timestamp,
                });
            }
            EntityType::Player => {
                let local_player_id = cache.player.id;
                let enc = cache.current_encounter_mut();
                let Some(player) = enc.roster.players.get(&entity.log_id) else {
                    continue;
                };
                if player.is_dead {
                    continue;
                }

                let entity_name = resolve(player.name).to_string();

                set_entity_death(enc, entity.log_id, &entity.entity_type, event.timestamp, 0);
                if check_all_players_dead(enc) {
                    lifecycle::revoke_victory_on_wipe(enc);
                }
                pvp::check_arena_round_outcome(enc, local_player_id);

                out.push(GameSignal::EntityDeath {
                    entity_id: entity.log_id,
                    entity_type: entity.entity_type,
                    npc_id: 0,
                    entity_name,
                    killer_id: 0,
                    timestamp: event.timestamp,
                });
            }
            _ => {}
        }
    }
}

/// Per instance (log_id), so each spawn of an NPC type fires it.
pub fn handle_npc_first_seen(event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
    for entity in [&event.source_entity, &event.target_entity] {
        if entity.entity_type != EntityType::Npc || entity.class_id == 0 || entity.log_id == 0 {
            continue;
        }

        if cache
            .current_encounter_mut()
            .roster
            .seen_npc_instances
            .insert(entity.log_id)
        {
            cache.observe_npc(entity.log_id);
            // A corpse from the pull before
            if cache
                .current_encounter()
                .roster
                .prior_dead_npc_log_ids
                .contains(&entity.log_id)
            {
                continue;
            }
            out.push(GameSignal::NpcFirstSeen {
                entity_id: entity.log_id,
                npc_id: entity.class_id,
                entity_name: resolve(entity.name).to_string(),
                timestamp: event.timestamp,
            });
        }
    }
    // Ahead of boss detection, so a pull in the new instance starts its clock
    if let Some(run_started) = cache.take_instance_reset() {
        out.push(GameSignal::InstanceReset {
            run_started,
            timestamp: event.timestamp,
        });
    }
}

pub fn handle_target_changed(event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
    match event.effect.effect_id {
        effect_id::TARGETSET => {
            out.push(GameSignal::TargetChanged {
                source_id: event.source_entity.log_id,
                source_entity_type: event.source_entity.entity_type,
                source_npc_id: event.source_entity.class_id,
                source_name: event.source_entity.name,
                target_id: event.target_entity.log_id,
                target_entity_type: event.target_entity.entity_type,
                target_name: event.target_entity.name,
                target_npc_id: event.target_entity.class_id,
                timestamp: event.timestamp,
            });
            let enc = cache.current_encounter_mut();
            track_event_entities(enc, event);
            enc.roster
                .set_entity_target(event.source_entity.log_id, event.target_entity.log_id);
        }
        effect_id::TARGETCLEARED => {
            out.push(GameSignal::TargetCleared {
                source_id: event.source_entity.log_id,
                timestamp: event.timestamp,
            });
            let enc = cache.current_encounter_mut();
            track_event_entities(enc, event);
            enc.roster.clear_entity_target(event.source_entity.log_id);
        }
        _ => {}
    }
}
