use chrono::NaiveDateTime;

use crate::combat_log::{CombatEvent, EntityType};
use crate::encounter::{CombatEncounter, EncounterState};
use crate::game_data::{BATTLE_REZ_ABILITY_IDS, SCRIPTED_REVIVE_EFFECT_IDS, effect_id, effect_type_id};
use crate::state::SessionCache;

/// Track battle rez casts targeting the local player.
///
/// Records the caster when a battle rez is activated targeting the local player, and
/// drops that caster on their own interrupt/cancel. `local_player_revived` reads the
/// pending casters to tell a battle rez (combat continues) from an OOC revive (combat ends).
pub fn track_battle_rez(event: &CombatEvent, cache: &mut SessionCache) {
    let eid = event.effect.effect_id;

    // A) Battle rez activated — check if caster is targeting local player
    if eid == effect_id::ABILITYACTIVATE && BATTLE_REZ_ABILITY_IDS.contains(&event.action.action_id) {
        let caster = event.source_entity.log_id;
        let local = cache.player.id;
        if let Some(enc) = cache.current_encounter_mut()
            && (enc.roster.get_current_target(caster) == Some(local) || battle_rez_implies_local(enc, caster, local))
        {
            if !enc.revives.battle_rez_casters.contains(&caster) {
                enc.revives.battle_rez_casters.push(caster);
            }
            tracing::debug!("[BATTLE_REZ] Pending battle rez on local player at {}", event.timestamp);
        }
        return;
    }

    // B) Battle rez interrupted or canceled — drop that caster only; another
    // caster's rez may still be pending (the game cancels the redundant cast)
    if (eid == effect_id::ABILITYINTERRUPT || eid == effect_id::ABILITYCANCEL)
        && BATTLE_REZ_ABILITY_IDS.contains(&event.action.action_id)
    {
        let caster = event.source_entity.log_id;
        if let Some(enc) = cache.current_encounter_mut()
            && let Some(idx) = enc.revives.battle_rez_casters.iter().position(|&c| c == caster)
        {
            enc.revives.battle_rez_casters.swap_remove(idx);
            tracing::debug!("[BATTLE_REZ] Battle rez canceled/interrupted at {}", event.timestamp);
        }
        return;
    }

    // C) Scripted revive effect applied to local player (e.g., Boon of the Spirit on Revan)
    if event.effect.type_id == effect_type_id::APPLYEFFECT
        && SCRIPTED_REVIVE_EFFECT_IDS.contains(&eid)
        && event.source_entity.log_id == cache.player.id
        && let Some(enc) = cache.current_encounter_mut()
    {
        // Scripted revives have no caster to cancel; key them by the effect id
        if !enc.revives.battle_rez_casters.contains(&eid) {
            enc.revives.battle_rez_casters.push(eid);
        }
        tracing::debug!(
            "[BATTLE_REZ] Scripted revive effect on local player at {}",
            event.timestamp
        );
    }
}

/// A battle rez only makes sense on a dead player. If the caster's tracked
/// target is not a dead player, the TargetSet was stale or lost (the game
/// drops state-change lines during brief log stalls, e.g. after a fall
/// death). When the local player is the only dead player, the rez is theirs.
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

/// The local player's Revived line: a pending battle rez landed (combat
/// continues), otherwise it was a medcenter/probe revive out of combat.
pub fn local_player_revived(enc: &mut CombatEncounter, timestamp: NaiveDateTime) {
    if !enc.revives.battle_rez_casters.is_empty() {
        enc.revives.battle_rez_casters.clear();
        tracing::debug!("[BATTLE_REZ] Battle rez landed on local player at {}", timestamp);
    } else if enc.lifecycle.state == EncounterState::InCombat {
        enc.revives.ooc_revive_time = Some(timestamp);
        tracing::info!(
            "[BATTLE_REZ] OOC revive detected for local player at {}, will end combat",
            timestamp
        );
    }
}

/// A real medcenter revive. The game reuses RECENTLY_REVIVED as a grace buff
/// outside of medcenter revives: ~5s at the moment of death (0 HP, before the
/// Death event) and on scripted safe-fall/transition drops (alive, any HP). A
/// medcenter revive is the only case where the apply lands at full HP on a
/// player we have marked dead (the Revived event follows ~3ms after the apply).
pub fn is_medcenter_revive(event: &CombatEvent, cache: &SessionCache) -> bool {
    event.effect.effect_id == effect_id::RECENTLY_REVIVED
        && event.effect.type_id == effect_type_id::APPLYEFFECT
        && event.source_entity.entity_type == EntityType::Player
        && event.source_entity.health.0 == event.source_entity.health.1
        && cache
            .current_encounter()
            // A medcenter respawn is routine in PvP (a warzone is one
            // encounter); the permanent-death latch is a PvE wipe rule.
            .filter(|enc| !enc.is_pvp())
            .and_then(|enc| enc.roster.players.get(&event.source_entity.log_id))
            .is_some_and(|p| p.is_dead)
}

/// Mark the player permanently dead for this encounter; for the local player,
/// start the soft-timeout wipe detection.
pub fn record_medcenter_revive(event: &CombatEvent, cache: &mut SessionCache) {
    let player_id = event.source_entity.log_id;
    let is_local_player = player_id == cache.player.id;
    tracing::debug!(
        "[ENCOUNTER] RECENTLY_REVIVED at {} - player_id: {}, is_local_player: {}",
        event.timestamp,
        player_id,
        is_local_player
    );
    // Only during active combat: a medcenter revive after a wipe must not
    // leak a stale timestamp into the next pull
    if let Some(enc) = cache.current_encounter_mut()
        && enc.lifecycle.state == EncounterState::InCombat
    {
        // Only players already tracked (no incomplete entries)
        if let Some(player) = enc.roster.players.get_mut(&player_id) {
            player.received_revive_immunity = true;
        }
        if is_local_player {
            enc.revives.immunity_time = Some(event.timestamp);
            // Player chose medcenter over a pending battle rez: clear the casters
            // so the revive immunity fallback handles it correctly
            enc.revives.battle_rez_casters.clear();
        }
    }
}
