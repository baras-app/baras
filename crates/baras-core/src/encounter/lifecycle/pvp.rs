use chrono::NaiveDateTime;

use crate::combat_log::{CombatEvent, EntityType};
use crate::encounter::{PvpFaction, metrics, roster};
use crate::game_data::{ARENA_ROUND_END_ABILITY_IDS, REBIRTH_ABILITY_ID, effect_id, effect_type_id};
use crate::state::SessionCache;

use crate::signal_processor::GameSignal;

use super::{EndReason, end_combat};

/// A warzone match is one encounter: respawn EnterCombat/ExitCombat never split it. The boundary is the "Rebirth"
/// full heal the game fires at every player when the match ends; zoning out is the fallback (quits/disconnects),
/// backdated to the final ExitCombat so scoreboard idle time isn't counted.
pub fn handle_in_combat_warzone(event: &CombatEvent, cache: &mut SessionCache) -> (Vec<GameSignal>, bool) {
    let mut signals = Vec::new();
    let timestamp = event.timestamp;

    let match_ended = event.effect.effect_id == effect_id::HEAL && event.action.action_id == REBIRTH_ABILITY_ID;
    if match_ended {
        cache.pvp_match_over = true;
        end_pvp_match(cache, &mut signals, timestamp, true, "Warzone match ended");
        return (signals, false);
    }

    if zoned_out(event, cache) {
        let exit_time = cache
            .current_encounter()
            .lifecycle
            .last_exit_combat_time
            .unwrap_or(timestamp);
        end_pvp_match(cache, &mut signals, exit_time, true, "Zoned out of warzone");
        return (signals, false);
    }

    let was_accumulated = accumulate_match_event(event, cache);
    (signals, was_accumulated)
}

/// Each round of a best-of-3 is its own encounter; stealth-outs and combat drops never split it. The game heals every
/// player to full via "Heal Target" the instant a round ends ("Rebirth" first when the match ends): the first such
/// heal ends the round, the rest of the burst lands in the next encounter's pre-combat buffer.
pub fn handle_in_combat_arena(event: &CombatEvent, cache: &mut SessionCache) -> (Vec<GameSignal>, bool) {
    let mut signals = Vec::new();
    let timestamp = event.timestamp;

    // Only a friendly-team wipe fails; a win or an undetermined round report success
    let round_success = || cache.current_encounter().pvp.arena_outcome != Some(crate::encounter::PvpOutcome::Loss);

    // Require damage before a round-end heal: arenas also fire a "Heal Target" prep burst ~30s before the barrier
    // drops, and a backfilling local player starts the encounter (via Deserter Detection) before it.
    let round_ended = event.effect.effect_id == effect_id::HEAL
        && ARENA_ROUND_END_ABILITY_IDS.contains(&event.action.action_id)
        && cache.current_encounter().lifecycle.last_damage_time.is_some();
    if round_ended {
        let success = round_success();
        if event.action.action_id == REBIRTH_ABILITY_ID {
            cache.current_encounter_mut().pvp.match_end = true;
            cache.pvp_match_over = true;
        }
        end_pvp_match(cache, &mut signals, timestamp, success, "Arena round ended");
        return (signals, false);
    }

    if zoned_out(event, cache) {
        // Quit/disconnect mid-round: backdate to the last combat activity
        let success = round_success();
        let lifecycle = &cache.current_encounter().lifecycle;
        let exit_time = lifecycle
            .last_exit_combat_time
            .max(lifecycle.last_damage_time)
            .unwrap_or(timestamp);
        end_pvp_match(cache, &mut signals, exit_time, success, "Zoned out of arena");
        return (signals, false);
    }

    let was_accumulated = accumulate_match_event(event, cache);
    (signals, was_accumulated)
}

/// Re-entering the same area (Voidstar round swap) is not a zone-out: the match continues.
fn zoned_out(event: &CombatEvent, cache: &SessionCache) -> bool {
    event.effect.type_id == effect_type_id::AREAENTERED
        && cache
            .current_encounter()
            .ident
            .area_id
            .is_some_and(|id| id != event.effect.effect_id)
}

/// Warzones always report success (win/loss isn't derivable from the log); arena rounds fail when the friendly team
/// was wiped.
fn end_pvp_match(
    cache: &mut SessionCache,
    signals: &mut Vec<GameSignal>,
    exit_time: NaiveDateTime,
    success: bool,
    reason: &str,
) {
    let encounter_id = cache.current_encounter().id;
    tracing::info!("[ENCOUNTER] {reason}, ending encounter {encounter_id} at {exit_time}");
    end_combat(cache, signals, exit_time, EndReason::Pvp { success });
}

fn accumulate_match_event(event: &CombatEvent, cache: &mut SessionCache) -> bool {
    let local_player_id = cache.player.id;
    let enc = cache.current_encounter_mut();

    roster::track_event_entities(enc, event);
    metrics::accumulate_data(enc, event, local_player_id);

    enc.pvp.factions.observe(event, local_player_id);

    if event.effect.effect_id == effect_id::DAMAGE {
        enc.lifecycle.last_damage_time = Some(event.timestamp);
        let target_id = event.target_entity.log_id;
        if event.source_entity.log_id == local_player_id
            && event.target_entity.entity_type == EntityType::Player
            && enc.pvp.factions.faction_of(target_id, local_player_id) == Some(PvpFaction::Enemy)
        {
            enc.pvp.score.record_hit(target_id, event.timestamp);
        }
    } else if event.effect.effect_id == effect_id::EXITCOMBAT {
        // Doesn't end the match, but is the backdate anchor when the player zones out
        enc.lifecycle.last_exit_combat_time = Some(event.timestamp);
    }

    true
}
