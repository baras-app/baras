use chrono::NaiveDateTime;

use super::hit::{Hit, StackChange};
use crate::encounter::EncounterState;
use crate::encounter::lifecycle::within_grace_window;
use crate::encounter::matching::{ChallengeContext, EntityInfo};
use crate::game_data::{effect_id, effect_type_id};
use crate::intern::resolve;
use crate::log::{CombatEvent, Entity, EntityType};
use crate::session::SessionCache;

/// Challenge data is polled with other combat metrics, not pushed via signals.
pub fn process_challenge_events(event: &CombatEvent, cache: &mut SessionCache) {
    let local_player_id = cache.player.id;
    // Shield absorbs count as the caster's healing
    let shield_credits = match cache.shields.credits() {
        [] => Vec::new(),
        credits => credits.to_vec(),
    };
    let enc = cache.current_encounter_mut();
    if !enc.challenges.is_active() {
        return;
    }
    // A kill ends combat at 0 boss HP, a few events before its Death line. Until that line everything counts; after
    // it only trailing player hits on a dead boss do (a boss still alive, like Brontes's Burn Hand, doesn't stretch
    // the window). Grace events after a wipe are downtime.
    if matches!(enc.lifecycle.state, EncounterState::PostCombat { .. }) {
        // The line that ends the window comes here before it closes the fight
        if !within_grace_window(enc, event.timestamp) {
            return;
        }
        let boss_ids = enc.challenges.boss_npc_ids();
        let is_boss = |e: &Entity| e.entity_type == EntityType::Npc && boss_ids.contains(&e.class_id);
        let is_dead = |e: &Entity| enc.roster.npcs.get(&e.log_id).is_some_and(|n| n.is_dead);
        let killed = enc
            .roster
            .npcs
            .values()
            .any(|n| n.is_dead && boss_ids.contains(&n.class_id));
        let tracker = &mut enc.challenges;
        let counts = if !killed {
            false
        } else if !tracker.is_boss_death_logged() {
            if event.effect.effect_id == effect_id::DEATH && is_boss(&event.target_entity) {
                tracker.set_boss_death_logged();
            }
            true
        } else {
            event.effect.effect_id == effect_id::DAMAGE
                && event.source_entity.entity_type == EntityType::Player
                && is_boss(&event.target_entity)
                && is_dead(&event.target_entity)
        };
        if !counts {
            return;
        }
        tracker.extend_finalized(event.timestamp);
    }
    let current_target_id = enc.roster.get_current_target(local_player_id);

    let source = entity_to_info(&event.source_entity, local_player_id, current_target_id);
    let target = entity_to_info(&event.target_entity, local_player_id, current_target_id);

    // The tracker is a disjoint field, so it can be mutated alongside the borrowed context
    let boss_npc_ids = enc.challenges.boss_npc_ids();
    let ctx = ChallengeContext {
        current_phase: enc.mechanics.current_phase.as_deref(),
        counters: &enc.mechanics.counters,
        npcs: &enc.roster.npcs,
        boss_npc_ids: &boss_npc_ids,
    };
    let tracker = &mut enc.challenges;

    let hit = Hit {
        source: &source,
        target: Some(&target),
        ability_id: Some(event.action.action_id as u64),
        effect_id: None,
        at: event.timestamp,
    };
    let details = &event.details;
    match event.effect.effect_id {
        effect_id::DAMAGE => {
            tracker.process_damage(&ctx, &hit, details.dmg_amount as i64, details.dmg_absorbed as i64);
            for credit in &shield_credits {
                let Some(caster) = enc.roster.players.get(&credit.source_id) else {
                    continue;
                };
                let caster = EntityInfo {
                    entity_id: caster.id,
                    name: resolve(caster.name),
                    is_player: true,
                    is_local_player: caster.id == local_player_id,
                    is_current_target: current_target_id == Some(caster.id),
                    npc_id: None,
                };
                let absorb = Hit {
                    source: &caster,
                    ability_id: Some(credit.effect_id as u64),
                    ..hit
                };
                tracker.process_healing(&ctx, &absorb, credit.amount, credit.amount);
            }
        }
        effect_id::HEAL => {
            tracker.process_healing(&ctx, &hit, details.heal_amount as i64, details.heal_effective as i64);
        }
        effect_id::ABILITYACTIVATE => tracker.process_ability(&ctx, &hit),
        effect_id::ABILITYINTERRUPT => tracker.process_interrupt(&ctx, &Hit { target: None, ..hit }),
        _ => {
            let change = match event.effect.type_id {
                effect_type_id::APPLYEFFECT => Some(StackChange::Applied(details.charges)),
                effect_type_id::MODIFYCHARGES => Some(StackChange::Changed(details.charges)),
                effect_type_id::REMOVEEFFECT => Some(StackChange::Removed),
                _ => None,
            };
            if let Some(change) = change {
                let hit = Hit {
                    ability_id: None,
                    effect_id: Some(event.effect.effect_id as u64),
                    ..hit
                };
                tracker.process_effect(&ctx, &hit, change);
            }
        }
    }

    tracker.update_condition_tracking(&ctx, event.timestamp);
}

/// For counters that moved between two lines
pub(crate) fn update_windows(cache: &mut SessionCache, at: NaiveDateTime) {
    let enc = cache.current_encounter_mut();
    if !enc.challenges.is_active() || enc.lifecycle.state != EncounterState::InCombat {
        return;
    }
    let boss_npc_ids = enc.challenges.boss_npc_ids();
    let ctx = ChallengeContext {
        current_phase: enc.mechanics.current_phase.as_deref(),
        counters: &enc.mechanics.counters,
        npcs: &enc.roster.npcs,
        boss_npc_ids: &boss_npc_ids,
    };
    enc.challenges.update_condition_tracking(&ctx, at);
}

fn entity_to_info(entity: &Entity, local_player_id: i64, current_target_id: Option<i64>) -> EntityInfo {
    let is_current_target = current_target_id == Some(entity.log_id);
    match entity.entity_type {
        EntityType::Player => EntityInfo {
            entity_id: entity.log_id,
            name: resolve(entity.name),
            is_player: true,
            is_local_player: entity.log_id == local_player_id,
            is_current_target,
            npc_id: None,
        },
        EntityType::Npc | EntityType::Companion => EntityInfo {
            entity_id: entity.log_id,
            name: resolve(entity.name),
            is_player: false,
            is_local_player: false,
            is_current_target,
            npc_id: Some(entity.class_id),
        },
        _ => EntityInfo::default(),
    }
}
