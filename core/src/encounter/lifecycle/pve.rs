use chrono::NaiveDateTime;

use crate::combat_log::CombatEvent;
use crate::encounter::{CombatEncounter, identification, metrics, roster};
use crate::game_data::{DESERTER_DETECTION_EFFECT_IDS, PvpAreaKind, effect_id, effect_type_id};
use crate::state::SessionCache;

use crate::signal_processor::GameSignal;

use super::{
    EncounterState, EndReason, due_timeout, end_combat, open_grace_window, pvp, start_combat, within_grace_window,
};

/// `was_accumulated`: whether the event was added to accumulated_data (for parquet write filtering).
pub fn advance_combat_state(event: &CombatEvent, cache: &mut SessionCache) -> (Vec<GameSignal>, bool) {
    let effect_id = event.effect.effect_id;
    let timestamp = event.timestamp;

    match cache.current_encounter().lifecycle.state.clone() {
        EncounterState::NotStarted => handle_not_started(event, cache, effect_id, timestamp),
        EncounterState::InCombat => {
            // PvP instances replace all PvE boundary logic (timeouts, revive splits, wipe detection, ExitCombat ends)
            // with their own rules.
            match cache.current_encounter().pvp_kind() {
                Some(PvpAreaKind::Warzone) => pvp::handle_in_combat_warzone(event, cache),
                Some(PvpAreaKind::Arena) => pvp::handle_in_combat_arena(event, cache),
                None => handle_in_combat(event, cache),
            }
        }
        EncounterState::PostCombat { exit_time } => handle_post_combat(event, cache, effect_id, exit_time),
    }
}

fn handle_not_started(
    event: &CombatEvent,
    cache: &mut SessionCache,
    effect_id: i64,
    timestamp: NaiveDateTime,
) -> (Vec<GameSignal>, bool) {
    let mut signals = Vec::new();
    let mut was_accumulated = false;
    let local_player_id = cache.player.id;
    let enc = cache.current_encounter();

    // PvP round start: "Deserter Detection" lands on players in the spawn area at the barrier drop, before any
    // EnterCombat; the game clocks PvP DPS/HPS from there. Only the local player's counts: backfill players joining
    // mid-match also get it. EnterCombat stays the fallback (logging started mid-match).
    let pvp_round_started = event.effect.type_id == effect_type_id::APPLYEFFECT
        && DESERTER_DETECTION_EFFECT_IDS.contains(&effect_id)
        && cache.player_initialized
        && event.target_entity.log_id == cache.player.id
        && enc.is_pvp();

    // Still in combat from leftover adds, so no EnterCombat will come for this pull
    let boss_pulled = identification::detect_boss_pull(enc, event);

    // Combat on the scoreboard screen after the match ended isn't a fight
    let after_pvp_match = cache.pvp_match_over && enc.is_pvp();

    if (effect_id == effect_id::ENTERCOMBAT || pvp_round_started || boss_pulled) && !after_pvp_match {
        let enc = cache.current_encounter_mut();
        enc.ident.boss_engaged = boss_pulled;
        start_combat(enc, event, local_player_id);
        was_accumulated = true;

        signals.push(GameSignal::CombatStarted {
            timestamp,
            encounter_id: enc.id,
        });
    } else if effect_id != effect_id::DAMAGE {
        // Buffer non-damage events for the upcoming encounter (skip pre-combat damage)
        let enc = cache.current_encounter_mut();
        metrics::accumulate_data(enc, event, local_player_id);
        was_accumulated = true;
    }

    (signals, was_accumulated)
}

/// The rules run in this order; the first that applies decides what the event does.
fn handle_in_combat(event: &CombatEvent, cache: &mut SessionCache) -> (Vec<GameSignal>, bool) {
    let mut signals = Vec::new();
    let local_player_id = cache.player.id;
    let timestamp = event.timestamp;
    let enc = cache.current_encounter();

    // Event time, so it also runs on historical logs. The revive timeout covers speedruns where players die to trash,
    // revive at the medcenter and quick-travel to the boss room.
    if let Some((exit_time, reason)) = due_timeout(enc, timestamp) {
        tracing::info!(
            "[ENCOUNTER] {:?} at {}, ending encounter {} at {}",
            reason,
            timestamp,
            enc.id,
            exit_time
        );

        end_combat(cache, &mut signals, exit_time, reason);
        let (new_signals, new_accumulated) = advance_combat_state(event, cache);
        signals.extend(new_signals);
        return (signals, new_accumulated);
    }

    if let Some(reason) = boss_split_reason(enc, event) {
        return split_on_boss_pull(event, cache, reason);
    }

    let enc = cache.current_encounter_mut();
    if !enc.ident.boss_engaged && identification::detect_boss_pull(enc, event) {
        enc.ident.boss_engaged = true;
    }

    if event.effect.effect_id == effect_id::ENTERCOMBAT {
        return enter_combat_during_combat(event, cache);
    }

    if event.effect.type_id == effect_type_id::AREAENTERED {
        // AreaEntered always ends the encounter (medcenter, left instance, disconnect), over any victory-trigger
        // logic
        tracing::info!("[ENCOUNTER] AREAENTERED at {}, ending encounter {}", timestamp, enc.id);
        end_combat(cache, &mut signals, timestamp, EndReason::ZoneOut);
        return (signals, false);
    }

    if exit_condition_met(event, cache) {
        exit_or_open_grace(cache, &mut signals, timestamp);
        return (signals, false);
    }

    let enc = cache.current_encounter_mut();
    let holding_for_victory = enc.ident.holds_until_victory() && !enc.lifecycle.victory_triggered;
    roster::track_event_entities(enc, event);
    metrics::accumulate_data(enc, event, local_player_id);
    if event.effect.effect_id == effect_id::DAMAGE && !holding_for_victory {
        enc.lifecycle.last_damage_time = Some(timestamp);
    }
    (signals, true)
}

/// A fresh live instance of a single_instance boss class: the fight reset and was re-pulled without a wipe or victory
/// (Zorn & Toth pulled with a player outside the arena). A boss engaging while the raid still fights the pack before
/// it splits the same way: the running encounter becomes trash.
fn boss_split_reason(enc: &CombatEncounter, event: &CombatEvent) -> Option<EndReason> {
    if identification::detect_pull_during_trash(enc, event) {
        Some(EndReason::PulledDuringTrash)
    } else if !enc.lifecycle.victory_triggered && identification::detect_boss_reset(enc, event) {
        Some(EndReason::Reset)
    } else {
        None
    }
}

/// The re-pull's EnterCombat was already swallowed as a rejoin, so the new encounter may have to start on this event.
fn split_on_boss_pull(event: &CombatEvent, cache: &mut SessionCache, reason: EndReason) -> (Vec<GameSignal>, bool) {
    let mut signals = Vec::new();
    let local_player_id = cache.player.id;
    let timestamp = event.timestamp;
    let enc = cache.current_encounter();
    let exit_time = enc.lifecycle.last_damage_time.unwrap_or(timestamp);

    tracing::info!(
        "[ENCOUNTER] Boss {:?} detected at {}, ending encounter {} at {}",
        reason,
        timestamp,
        enc.id,
        exit_time
    );

    let new_encounter_id = end_combat(cache, &mut signals, exit_time, reason);
    let enc = cache.current_encounter_mut();
    let is_pull = identification::detect_boss_pull(enc, event);
    if is_pull || event.effect.effect_id == effect_id::DAMAGE {
        // Reset first noticed mid-combat: the re-pull's EnterCombat was already swallowed, so start immediately
        enc.ident.boss_engaged = is_pull;
        start_combat(enc, event, local_player_id);
        signals.push(GameSignal::CombatStarted {
            timestamp,
            encounter_id: new_encounter_id,
        });
        (signals, true)
    } else {
        // Detected pre-pull (usually a TargetSet on the fresh instance): buffer and let the upcoming EnterCombat
        // start combat with an accurate timestamp
        let (new_signals, new_accumulated) = advance_combat_state(event, cache);
        signals.extend(new_signals);
        (signals, new_accumulated)
    }
}

/// It only fires for the local player, so it is a rejoin after a battle rez unless the pull is over in one of two
/// ways.
fn enter_combat_during_combat(event: &CombatEvent, cache: &mut SessionCache) -> (Vec<GameSignal>, bool) {
    let mut signals = Vec::new();
    let local_player_id = cache.player.id;
    let timestamp = event.timestamp;
    let enc = cache.current_encounter();

    // Victory-trigger encounters (Coratanni): players can die, medcenter and run back while the raid fights on.
    // Difficulty-aware (Trandos on Story/Veteran use normal flow)
    let ended = if enc.ident.holds_until_victory() {
        if !enc.lifecycle.victory_triggered {
            // Before victory: a rejoin. Wipes here are split earlier via the revive immunity timeout.
            tracing::info!(
                "[ENCOUNTER] EnterCombat during InCombat at {} - victory-trigger encounter, ignoring (rejoin)",
                timestamp
            );
            return (signals, false);
        }
        tracing::info!(
            "[ENCOUNTER] EnterCombat after victory trigger at {}, ending encounter {} (victory)",
            timestamp,
            enc.id
        );
        EndReason::Exit
    } else {
        // Revive immunity (medcenter/probe revive) means a new pull after a wipe, not a battle-rez rejoin
        let player_info = enc.roster.players.get(&local_player_id);
        let local_player_has_revive_immunity = player_info.is_some_and(|p| p.received_revive_immunity);

        tracing::info!(
            "[ENCOUNTER] EnterCombat during InCombat at {} - player_id: {}, player_found: {}, revive_immunity: {}",
            timestamp,
            local_player_id,
            player_info.is_some(),
            local_player_has_revive_immunity
        );

        if !local_player_has_revive_immunity {
            return (signals, false);
        }
        tracing::info!(
            "[ENCOUNTER] Local player re-entering combat after medcenter revive at {}, ending encounter {} (wipe)",
            timestamp,
            enc.id
        );
        EndReason::Repull
    };

    let new_encounter_id = end_combat(cache, &mut signals, timestamp, ended);
    start_combat(cache.current_encounter_mut(), event, local_player_id);
    signals.push(GameSignal::CombatStarted {
        timestamp,
        encounter_id: new_encounter_id,
    });
    (signals, true)
}

fn exit_condition_met(event: &CombatEvent, cache: &SessionCache) -> bool {
    let enc = cache.current_encounter();
    let effect_id = event.effect.effect_id;
    let applied = event.effect.type_id == effect_type_id::APPLYEFFECT;
    let victory_triggered = enc.lifecycle.victory_triggered;

    if enc.roster.all_players_dead {
        return true;
    }
    // A victory-trigger encounter that hasn't triggered ignores every other exit condition
    if enc.ident.holds_until_victory() && !victory_triggered {
        return false;
    }

    effect_id == effect_id::EXITCOMBAT
        || trash_combat_over(event, cache)
        || all_kill_targets_dead(enc)
        // The local player clicked revive. Only ends non-boss encounters: SWTOR log buffering can deliver
        // RECENTLY_REVIVED before other players' DEATH events, so boss fights rely on the wipe or the kill targets.
        || (applied
            && effect_id == effect_id::RECENTLY_REVIVED
            && cache.player_initialized
            && event.source_entity.log_id == cache.player.id
            && !is_boss_encounter(enc))
        || enc.revives.ooc_revive_time.is_some()
        // A conversation after the victory trigger is a definitive end: no conversations in combat
        || (victory_triggered
            && applied
            && effect_id == effect_id::CONVERSATION
            && cache.player_initialized
            && event.target_entity.log_id == cache.player.id)
}

/// The victory condition of a boss without a victory trigger
fn all_kill_targets_dead(enc: &CombatEncounter) -> bool {
    let Some(def_idx) = enc.active_boss_idx() else {
        return false;
    };
    // Runs per event, so it scans the definition directly instead of collecting a set
    let boss_def = &enc.boss_definitions()[def_idx];
    let mut kill_target_instances = enc
        .roster
        .npcs
        .values()
        .filter(|npc| boss_def.kill_targets().any(|e| e.ids.contains(&npc.class_id)))
        .peekable();

    // HP <= 0 counts as dead: the game sometimes never logs the death event
    kill_target_instances.peek().is_some() && kill_target_instances.all(|npc| npc.is_dead || npc.current_hp <= 0)
}

fn is_boss_encounter(enc: &CombatEncounter) -> bool {
    !enc.boss_definitions().is_empty() || enc.roster.npcs.values().any(|npc| npc.is_boss)
}

/// A first exit opens the grace window; an exit inside a window that an EnterCombat interrupted is the real one after
/// a fake enter (holocron case) and ends the pull.
fn exit_or_open_grace(cache: &mut SessionCache, signals: &mut Vec<GameSignal>, timestamp: NaiveDateTime) {
    let enc = cache.current_encounter();
    if within_grace_window(enc, timestamp)
        && let Some(exit_time) = enc.lifecycle.grace_exit
    {
        tracing::info!(
            "[COMBAT-STATE] Ending encounter {} at {} (within grace window)",
            enc.id,
            exit_time
        );
        end_combat(cache, signals, exit_time, EndReason::Exit);
    } else {
        tracing::info!(
            "[ENCOUNTER] Starting grace window at {}, encounter {}",
            timestamp,
            enc.id
        );
        open_grace_window(cache.current_encounter_mut(), timestamp);
    }
}

/// `[area.combat_end]`: the final kill died and only lingering NPCs are left alive.
fn trash_combat_over(event: &CombatEvent, cache: &SessionCache) -> bool {
    use crate::combat_log::EntityType;

    if event.effect.effect_id != effect_id::DEATH {
        return false;
    }
    let Some(rule) = cache.combat_end() else {
        return false;
    };
    let enc = cache.current_encounter();
    if enc.active_boss_idx().is_some()
        || !rule.final_kills.contains(&event.target_entity.class_id)
        || !rule.applies_to(enc.ident.difficulty)
    {
        return false;
    }
    let mut alive = enc
        .roster
        .npcs
        .values()
        .filter(|n| n.entity_type == EntityType::Npc && !n.is_dead && n.current_hp > 0)
        .peekable();
    alive.peek().is_some() && alive.all(|n| rule.lingering.contains(&n.class_id))
}

fn handle_post_combat(
    event: &CombatEvent,
    cache: &mut SessionCache,
    effect_id: i64,
    exit_time: NaiveDateTime,
) -> (Vec<GameSignal>, bool) {
    let mut signals = Vec::new();
    let mut was_accumulated = false;
    let local_player_id = cache.player.id;
    let timestamp = event.timestamp;

    // During the grace window only ENTERCOMBAT matters (restores combat)
    let in_grace_window = within_grace_window(cache.current_encounter(), timestamp);

    if effect_id == effect_id::ENTERCOMBAT {
        if in_grace_window {
            let enc = cache.current_encounter_mut();
            enc.lifecycle.state = EncounterState::InCombat;
            enc.lifecycle.exit_combat_time = None;
            enc.metrics.track_event_line(event.line_number);
            // grace_exit stays set for a quick second exit; grace window events are not accumulated
        } else {
            let new_encounter_id = end_combat(cache, &mut signals, exit_time, EndReason::Exit);
            start_combat(cache.current_encounter_mut(), event, local_player_id);
            was_accumulated = true;

            signals.push(GameSignal::CombatStarted {
                timestamp,
                encounter_id: new_encounter_id,
            });
        }
    } else if in_grace_window {
        // Grace window events belong to this encounter: accumulate them so trailing deaths/damage reach parquet (NPC
        // deaths after ExitCombat)
        let enc = cache.current_encounter_mut();
        metrics::accumulate_data(enc, event, local_player_id);
        was_accumulated = true;
    } else if effect_id == effect_id::DAMAGE {
        end_combat(cache, &mut signals, exit_time, EndReason::Exit);
    } else {
        end_combat(cache, &mut signals, exit_time, EndReason::Exit);
        let enc = cache.current_encounter_mut();
        metrics::accumulate_data(enc, event, local_player_id);
        was_accumulated = true;
    }

    (signals, was_accumulated)
}
