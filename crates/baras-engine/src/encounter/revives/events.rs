use chrono::NaiveDateTime;

use crate::encounter::{CombatEncounter, EncounterState};
use crate::game_data::{BATTLE_REZ_ABILITY_IDS, SCRIPTED_REVIVE_EFFECT_IDS, effect_id, effect_type_id};
use crate::log::{CombatEvent, EntityType};
use crate::session::Session;

/// `local_player_revived` reads the pending casters to tell a battle rez (combat continues) from an OOC revive
/// (combat ends).
pub fn track_battle_rez(event: &CombatEvent, cache: &mut Session) {
    let eid = event.effect.effect_id;

    if eid == effect_id::ABILITYACTIVATE && BATTLE_REZ_ABILITY_IDS.contains(&event.action.action_id) {
        let caster = event.source_entity.log_id;
        let local = cache.player.id;
        let enc = cache.current_encounter_mut();
        if enc.roster.get_current_target(caster) == Some(local) || battle_rez_implies_local(enc, caster, local) {
            if !enc.revives.battle_rez_casters.contains(&caster) {
                enc.revives.battle_rez_casters.push(caster);
            }
            tracing::debug!(at = %event.timestamp, caster, "Battle rez cast on the local player");
        }
        return;
    }

    // Interrupted or canceled: drop that caster only; another caster's rez may still be pending (the game cancels the
    // redundant cast)
    if (eid == effect_id::ABILITYINTERRUPT || eid == effect_id::ABILITYCANCEL)
        && BATTLE_REZ_ABILITY_IDS.contains(&event.action.action_id)
    {
        let caster = event.source_entity.log_id;
        let enc = cache.current_encounter_mut();
        if let Some(idx) = enc.revives.battle_rez_casters.iter().position(|&c| c == caster) {
            enc.revives.battle_rez_casters.swap_remove(idx);
            tracing::debug!(at = %event.timestamp, caster, "Battle rez canceled or interrupted");
        }
        return;
    }

    // Scripted revive effect on the local player (e.g. Boon of the Spirit on Revan)
    if event.effect.type_id == effect_type_id::APPLYEFFECT
        && SCRIPTED_REVIVE_EFFECT_IDS.contains(&eid)
        && event.source_entity.log_id == cache.player.id
    {
        let enc = cache.current_encounter_mut();
        // Scripted revives have no caster to cancel; key them by the effect id
        if !enc.revives.battle_rez_casters.contains(&eid) {
            enc.revives.battle_rez_casters.push(eid);
        }
        tracing::debug!(at = %event.timestamp, effect = eid, "Scripted revive on the local player");
    }
}

/// If the caster's tracked target is not a dead player, the TargetSet was stale or lost (the game drops state-change
/// lines during brief log stalls, e.g. after a fall death). When the local player is the only dead player, the rez is
/// theirs.
fn battle_rez_implies_local(enc: &CombatEncounter, caster_id: i64, local_id: i64) -> bool {
    let target_is_dead_player = enc
        .roster
        .get_current_target(caster_id)
        .and_then(|tid| enc.roster.players.get(&tid))
        .is_some_and(|p| p.is_dead);
    !target_is_dead_player
        && enc.roster.players.get(&local_id).is_some_and(|p| p.is_dead)
        && enc.roster.players.values().filter(|p| p.is_dead).count() == 1
}

/// A pending battle rez landed (combat continues), otherwise a medcenter/probe revive out of combat.
pub fn local_player_revived(enc: &mut CombatEncounter, timestamp: NaiveDateTime) {
    if !enc.revives.battle_rez_casters.is_empty() {
        enc.revives.battle_rez_casters.clear();
        tracing::debug!(fight = enc.id, at = %timestamp, "Battle rez landed on the local player");
    } else if enc.lifecycle.state == EncounterState::InCombat {
        enc.revives.ooc_revive_time = Some(timestamp);
        tracing::debug!(fight = enc.id, at = %timestamp, "Local player revived out of combat: the fight ends");
    }
}

/// The game reuses RECENTLY_REVIVED as a grace buff: ~5s at the moment of death (0 HP, before the Death event) and on
/// scripted safe-fall drops (alive, any HP). Only a medcenter revive applies it at full HP on a player marked dead
/// (Revived follows ~3ms later).
pub fn is_medcenter_revive(event: &CombatEvent, cache: &Session) -> bool {
    event.effect.effect_id == effect_id::RECENTLY_REVIVED
        && event.effect.type_id == effect_type_id::APPLYEFFECT
        && event.source_entity.entity_type == EntityType::Player
        && event.source_entity.health.0 == event.source_entity.health.1
        // A medcenter respawn is routine in PvP (a warzone is one encounter); the permanent-death latch is a PvE wipe
        // rule
        && !cache.current_encounter().is_pvp()
        && cache
            .current_encounter()
            .roster
            .players
            .get(&event.source_entity.log_id)
            .is_some_and(|p| p.is_dead)
}

/// For the local player, also starts the soft-timeout wipe detection.
pub fn record_medcenter_revive(event: &CombatEvent, cache: &mut Session) {
    let player_id = event.source_entity.log_id;
    let is_local_player = player_id == cache.player.id;
    tracing::debug!(at = %event.timestamp, player = player_id, is_local_player, "Medcenter revive");
    // Only during active combat: a medcenter revive after a wipe must not leak a stale timestamp into the next pull
    let enc = cache.current_encounter_mut();
    if enc.lifecycle.state == EncounterState::InCombat {
        if let Some(player) = enc.roster.players.get_mut(&player_id) {
            player.received_revive_immunity = true;
        }
        if is_local_player {
            enc.revives.immunity_time = Some(event.timestamp);
            // Medcenter chosen over a pending battle rez: clear the casters so the revive immunity fallback handles
            // it
            enc.revives.battle_rez_casters.clear();
        }
    }
}
