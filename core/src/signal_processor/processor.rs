use crate::combat_log::CombatEvent;
use crate::encounter::mechanics::{self, counter, phase};
use crate::encounter::{EncounterState, challenges, identification, lifecycle, pvp, revives, roster, shielding};
use crate::game_data::effect_type_id;
use crate::signal_processor::signal::GameSignal;
use crate::signal_processor::{area, emit, players};
use crate::state::cache::SessionCache;

/// Processes combat events, routes them to encounters, and emits signals.
/// This is the state machine that manages combat lifecycle.
pub struct EventProcessor;

impl Default for EventProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl EventProcessor {
    pub fn new() -> Self {
        Self
    }

    /// Process an incoming event.
    /// Updates the cache and returns signals for cross-cutting concerns.
    /// Returns the event back along with signals to avoid cloning.
    /// The bool indicates whether the event was accumulated (for parquet filtering).
    pub fn process_event(
        &mut self,
        event: CombatEvent,
        cache: &mut SessionCache,
    ) -> (Vec<GameSignal>, CombatEvent, bool) {
        let mut signals = Vec::with_capacity(8);

        // ═══════════════════════════════════════════════════════════════════════
        // PHASE 1: Global Event Handlers (state-independent)
        // ═══════════════════════════════════════════════════════════════════════

        // 1a. Shield attribution (read by challenges, metrics and the parquet writer)
        shielding::track_shields(&event, cache);

        // 1a'. Last-known entity positions (read by position-constrained triggers;
        // must run first so all downstream evaluation sees this event's coordinates)
        if let Some(enc) = cache.current_encounter_mut() {
            enc.roster.update_entity_positions(&event);
        }
        area::check_operation_timer_start(&event, cache, &mut signals);

        // AreaEntered and EnterCombat are emitted for the local player. Remember
        // that identity before the entity-ID-sorted discipline batch arrives.
        players::observe_local_player_identity(&event, cache);

        // 1a. Player/discipline tracking
        // Deferred inferred-discipline eviction after an area change: wait until
        // the prior encounter is finalized (state NotStarted) so its summary
        // snapshots disciplines first — warzones often finalize via combat
        // timeout well after the zone-out AreaEntered.
        if cache.inferred_discipline_eviction_pending
            && cache
                .current_encounter()
                .is_none_or(|e| e.lifecycle.state == EncounterState::NotStarted)
        {
            cache.evict_inferred_disciplines();
        }
        players::handle_discipline_event(&event, cache, &mut signals);
        players::record_player_gear(&event, cache);
        players::detect_discipline_from_ability(&event, cache, &mut signals);
        players::update_registered_player_health(&event, cache);

        // 1b. Entity lifecycle (death/revive)
        roster::handle_entity_lifecycle(&event, cache, &mut signals);

        // 1b'. Synthetic death from 0 HP observation (handles missing death events
        // in 16-man and other content where SWTOR doesn't log entity death events)
        roster::handle_zero_hp_deaths(&event, cache, &mut signals);

        // 1c. Area transitions
        pvp::track_pvp_medals(&event, cache);
        area::handle_area_transition(&event, cache, &mut signals);

        // Detect missing area: if no AreaEntered has been seen after the first event,
        // the log file is incomplete (e.g., crash/disconnect caused SWTOR to resume
        // logging without emitting an initial AreaEntered).
        if !cache.missing_area && cache.current_area.area_id == 0 && event.effect.type_id != effect_type_id::AREAENTERED
        {
            cache.missing_area = true;
        }

        // 1d. NPC first seen tracking (for ANY NPC, not just bosses)
        roster::handle_npc_first_seen(&event, cache, &mut signals);

        // 1e. Boss encounter detection
        identification::detect_boss(&event, cache, &mut signals);

        // 1f. Boss HP tracking and phase transitions
        mechanics::handle_boss_hp_and_phases(&event, cache, &mut signals);

        // 1g. NPC Target Tracking
        roster::handle_target_changed(&event, cache, &mut signals);

        // 1h. Battle rez tracking (must run after target tracking and entity lifecycle)
        revives::track_battle_rez(&event, cache);

        // Refresh per-event evaluation caches now that the entity roster and
        // active boss for this event are finalized. The phase/counter trigger
        // evaluation below reads these; they rebuild only when the NPC roster
        // grows or the active boss/difficulty changes.
        if let Some(enc) = cache.current_encounter_mut() {
            mechanics::refresh_eval_caches(enc);
        }

        // ═══════════════════════════════════════════════════════════════════════
        // PHASE 2: Signal Emission (pure transformation)
        // ═══════════════════════════════════════════════════════════════════════

        emit::emit_effect_signals(&event, &mut signals);
        emit::emit_action_signals(&event, cache, &mut signals);
        emit::emit_damage_signals(&event, &mut signals);
        emit::emit_healing_signals(&event, &mut signals);
        emit::emit_threat_signals(&event, &mut signals);

        // Effect stack counters: update per-entity stack state and aggregate
        // Must run after effect signals are emitted, before the counter↔phase loop.
        signals.extend(counter::check_effect_stack_counters(cache, &signals, event.timestamp));

        // Check if current phase's end_trigger fired (emits PhaseEndTriggered signal)
        signals.extend(phase::check_phase_end_triggers(&event, cache, &signals));

        // ── Counter ↔ Phase fixed-point loop ────────────────────────────────
        //
        // Counters and phases can trigger each other:
        //   - Counter increments can satisfy counter_conditions on phases
        //   - Phase transitions produce PhaseChanged/PhaseEndTriggered signals
        //     that counters react to (PhaseEntered, PhaseEnded, AnyPhaseChange)
        //   - Counter changes produce CounterChanged signals that other counters
        //     or phases may react to (CounterReaches)
        //
        // We evaluate in a loop until no new signals are produced (fixed-point).
        // The watermark tracks which signals have already been processed so each
        // iteration only evaluates NEW signals — preventing double-counting.
        //
        // First iteration: evaluate counters against the raw event + all signals
        // so far (event-based triggers like AbilityCast only fire here).
        // Subsequent iterations: evaluate counters against new signals only.
        //
        // Phases are naturally idempotent (current_phase == target is skipped).
        // Counters are safe because each iteration only sees new signals via watermark.
        //
        // Termination: bounded by number of phases (each can enter at most once)
        // plus number of counters. Safety cap prevents infinite loops from
        // circular definitions.

        const MAX_ITERATIONS: usize = 20;
        let skip_time_phases = cache.is_in_grace_window();

        // First iteration: event-based counter evaluation
        let mut counter_seen = signals.len();
        signals.extend(counter::check_counter_increments(&event, cache, &signals));

        for iteration in 0..MAX_ITERATIONS {
            let watermark = signals.len();

            // Phases: check all transition types against current signal state
            signals.extend(phase::check_ability_phase_transitions(&event, cache, &signals));
            signals.extend(phase::check_entity_phase_transitions(cache, &signals, event.timestamp));
            if !skip_time_phases {
                signals.extend(phase::check_time_phase_transitions(cache, event.timestamp));
            }

            // Check if current phase's end_trigger fired from new signals
            signals.extend(phase::check_phase_end_triggers(&event, cache, &signals));

            // Evaluate counters against the signals they have not seen yet, including
            // counter changes from the event-based pass above
            let new_counter_signals =
                counter::check_counter_signal_triggers(cache, &signals[counter_seen..], event.timestamp);
            counter_seen = signals.len();
            signals.extend(new_counter_signals);

            // If still nothing new after counter eval, we're done
            if signals.len() == watermark {
                break;
            }

            if iteration == MAX_ITERATIONS - 1 {
                tracing::warn!(
                    "Counter/phase fixed-point loop hit safety cap ({MAX_ITERATIONS} iterations). \
                     Possible circular trigger definition."
                );
            }
        }

        // Boss shield activation/deactivation/depletion.
        // Runs after the full fixed-point loop so phase/counter signals are visible.
        mechanics::check_shield_triggers(&signals, cache);

        // Victory trigger detection (for special encounters like Coratanni)
        // Must happen after signals are emitted to support HP-based victory triggers
        mechanics::check_victory_trigger(&event, &signals, cache);

        // Process challenge metrics (accumulates values, polled with combat data)
        // Grace-window events reach the tracker too; it keeps only trailing hits on the dead boss
        challenges::process_challenge_events(&event, cache);

        // ═══════════════════════════════════════════════════════════════════════
        // PHASE 3: Combat State Machine
        // ═══════════════════════════════════════════════════════════════════════

        let (combat_signals, was_accumulated) = lifecycle::advance_combat_state(&event, cache);
        signals.extend(combat_signals);
        if was_accumulated && !cache.shields.credits().is_empty() {
            let credits = cache.shields.credits().to_vec();
            if let Some(enc) = cache.current_encounter_mut() {
                enc.metrics.credit_shielding(&credits);
            }
        }

        (signals, event, was_accumulated)
    }
}
