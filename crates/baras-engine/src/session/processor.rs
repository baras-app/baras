use crate::encounter::mechanics::{self, counter, phase};
use crate::encounter::{EncounterState, challenges, identification, lifecycle, pvp, revives, roster, shielding};
use crate::game_data::effect_type_id;
use crate::log::CombatEvent;
use crate::session::{Session, area, emit, players};
use crate::signal::GameSignal;

/// Everything a line does to the session. The bool is whether it counts to a pull and is recorded with it.
pub fn read_line(event: &CombatEvent, session: &mut Session) -> (Vec<GameSignal>, bool) {
    let mut signals = Vec::with_capacity(8);

    // ═══════════════════════════════════════════════════════════════════════
    // PHASE 1: Global Event Handlers (state-independent)
    // ═══════════════════════════════════════════════════════════════════════

    shielding::track_shields(event, session);

    // Positions first, so all downstream evaluation sees this event's coordinates
    let enc = session.current_encounter_mut();
    enc.roster.update_entity_positions(event);
    area::check_operation_timer_start(event, session, &mut signals);

    // AreaEntered and EnterCombat are emitted for the local player: remember it before the entity-ID-sorted
    // discipline batch arrives
    players::observe_local_player_identity(event, session);

    // Inferred-discipline eviction waits until the prior encounter is finalized (NotStarted) so its summary
    // snapshots them first; warzones often finalize via combat timeout well after the zone-out
    if session.inferred_discipline_eviction_pending
        && session.current_encounter().lifecycle.state == EncounterState::NotStarted
    {
        session.evict_inferred_disciplines();
    }
    players::handle_discipline_event(event, session, &mut signals);
    players::record_player_gear(event, session);
    players::detect_discipline_from_ability(event, session, &mut signals);
    players::update_registered_player_health(event, session);

    roster::handle_entity_lifecycle(event, session, &mut signals);

    // SWTOR doesn't always log deaths (e.g. 16-man): infer them from 0 HP
    roster::handle_zero_hp_deaths(event, session, &mut signals);

    pvp::track_pvp_medals(event, session);
    area::handle_area_transition(event, session, &mut signals);

    // No AreaEntered before the first event: a crash/disconnect resumed logging without one
    if !session.missing_area && session.current_area.area_id == 0 && event.effect.type_id != effect_type_id::AREAENTERED
    {
        session.missing_area = true;
    }

    // Any NPC, not just bosses
    roster::handle_npc_first_seen(event, session, &mut signals);

    identification::detect_boss(event, session, &mut signals);

    mechanics::handle_boss_hp_and_phases(event, session, &mut signals);

    roster::handle_target_changed(event, session, &mut signals);

    // Must run after target tracking and entity lifecycle
    revives::track_battle_rez(event, session);

    // The phase/counter evaluation below reads these caches; they rebuild only when the NPC roster grows or the
    // active boss changes
    let enc = session.current_encounter_mut();
    mechanics::refresh_eval_caches(enc);

    // ═══════════════════════════════════════════════════════════════════════
    // PHASE 2: Signal Emission (pure transformation)
    // ═══════════════════════════════════════════════════════════════════════

    emit::emit_effect_signals(event, &mut signals);
    emit::emit_action_signals(event, session, &mut signals);
    emit::emit_damage_signals(event, &mut signals);
    emit::emit_healing_signals(event, &mut signals);
    emit::emit_threat_signals(event, &mut signals);

    // Must run after effect signals are emitted, before the counter/phase loop
    signals.extend(counter::check_effect_stack_counters(session, &signals, event.timestamp));

    signals.extend(phase::check_phase_end_triggers(session, &signals, event.timestamp));

    // ── Counter ↔ Phase fixed-point loop ────────────────────────────────
    // Counters and phases trigger each other, so loop until no new signals. The watermark makes each iteration
    // see only new signals (no double counting); event-based triggers (AbilityCast) only fire on the first pass.
    // Phases are idempotent. The cap guards circular definitions.

    const MAX_ITERATIONS: usize = 20;
    let skip_time_phases = session.is_in_grace_window();

    let mut counter_seen = signals.len();
    signals.extend(counter::check_counter_signal_triggers(
        session,
        &signals,
        event.timestamp,
    ));

    for iteration in 0..MAX_ITERATIONS {
        let watermark = signals.len();

        signals.extend(phase::check_entity_phase_transitions(
            session,
            &signals,
            event.timestamp,
        ));
        if !skip_time_phases {
            signals.extend(phase::check_time_phase_transitions(session, event.timestamp));
        }

        signals.extend(phase::check_phase_end_triggers(session, &signals, event.timestamp));

        let new_counter_signals =
            counter::check_counter_signal_triggers(session, &signals[counter_seen..], event.timestamp);
        counter_seen = signals.len();
        signals.extend(new_counter_signals);

        if signals.len() == watermark {
            break;
        }

        if iteration == MAX_ITERATIONS - 1 {
            let fight = session.current_encounter();
            tracing::warn!(
                fight = fight.id,
                boss = fight.boss_or_trash(),
                at = %event.timestamp,
                "Phases and counters kept setting each other off and were cut off: a trigger may run in a circle"
            );
        }
    }

    // After the fixed-point loop so phase/counter signals are visible
    mechanics::check_shield_triggers(&signals, session);

    // After signal emission, for HP-based victory triggers
    mechanics::check_victory_trigger(&signals, event.timestamp, session);

    // Grace-window events reach the tracker too; it keeps only trailing hits on the dead boss
    challenges::process_challenge_events(event, session);

    // ═══════════════════════════════════════════════════════════════════════
    // PHASE 3: Combat State Machine
    // ═══════════════════════════════════════════════════════════════════════

    let (combat_signals, was_accumulated) = lifecycle::advance_combat_state(event, session);
    signals.extend(combat_signals);
    if was_accumulated && !session.shields.credits().is_empty() {
        let credits = session.shields.credits().to_vec();
        let enc = session.current_encounter_mut();
        enc.metrics.credit_shielding(&credits);
    }

    (signals, was_accumulated)
}
