use crate::combat_log::CombatEvent;
use crate::encounter::mechanics::{self, counter, phase};
use crate::encounter::{EncounterState, challenges, identification, lifecycle, pvp, revives, roster, shielding};
use crate::game_data::effect_type_id;
use crate::signal_processor::signal::GameSignal;
use crate::signal_processor::{area, emit, players};
use crate::state::cache::SessionCache;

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

    /// The bool is whether the event was accumulated (for parquet filtering).
    pub fn process_event(
        &mut self,
        event: CombatEvent,
        cache: &mut SessionCache,
    ) -> (Vec<GameSignal>, CombatEvent, bool) {
        let mut signals = Vec::with_capacity(8);

        // ═══════════════════════════════════════════════════════════════════════
        // PHASE 1: Global Event Handlers (state-independent)
        // ═══════════════════════════════════════════════════════════════════════

        shielding::track_shields(&event, cache);

        // Positions first, so all downstream evaluation sees this event's coordinates
        let enc = cache.current_encounter_mut();
        enc.roster.update_entity_positions(&event);
        area::check_operation_timer_start(&event, cache, &mut signals);

        // AreaEntered and EnterCombat are emitted for the local player: remember it before the entity-ID-sorted
        // discipline batch arrives
        players::observe_local_player_identity(&event, cache);

        // Inferred-discipline eviction waits until the prior encounter is finalized (NotStarted) so its summary
        // snapshots them first; warzones often finalize via combat timeout well after the zone-out
        if cache.inferred_discipline_eviction_pending
            && cache.current_encounter().lifecycle.state == EncounterState::NotStarted
        {
            cache.evict_inferred_disciplines();
        }
        players::handle_discipline_event(&event, cache, &mut signals);
        players::record_player_gear(&event, cache);
        players::detect_discipline_from_ability(&event, cache, &mut signals);
        players::update_registered_player_health(&event, cache);

        roster::handle_entity_lifecycle(&event, cache, &mut signals);

        // SWTOR doesn't always log deaths (e.g. 16-man): infer them from 0 HP
        roster::handle_zero_hp_deaths(&event, cache, &mut signals);

        pvp::track_pvp_medals(&event, cache);
        area::handle_area_transition(&event, cache, &mut signals);

        // No AreaEntered before the first event: a crash/disconnect resumed logging without one
        if !cache.missing_area && cache.current_area.area_id == 0 && event.effect.type_id != effect_type_id::AREAENTERED
        {
            cache.missing_area = true;
        }

        // Any NPC, not just bosses
        roster::handle_npc_first_seen(&event, cache, &mut signals);

        identification::detect_boss(&event, cache, &mut signals);

        mechanics::handle_boss_hp_and_phases(&event, cache, &mut signals);

        roster::handle_target_changed(&event, cache, &mut signals);

        // Must run after target tracking and entity lifecycle
        revives::track_battle_rez(&event, cache);

        // The phase/counter evaluation below reads these caches; they rebuild only when the NPC roster grows or the
        // active boss changes
        let enc = cache.current_encounter_mut();
        mechanics::refresh_eval_caches(enc);

        // ═══════════════════════════════════════════════════════════════════════
        // PHASE 2: Signal Emission (pure transformation)
        // ═══════════════════════════════════════════════════════════════════════

        emit::emit_effect_signals(&event, &mut signals);
        emit::emit_action_signals(&event, cache, &mut signals);
        emit::emit_damage_signals(&event, &mut signals);
        emit::emit_healing_signals(&event, &mut signals);
        emit::emit_threat_signals(&event, &mut signals);

        // Must run after effect signals are emitted, before the counter/phase loop
        signals.extend(counter::check_effect_stack_counters(cache, &signals, event.timestamp));

        signals.extend(phase::check_phase_end_triggers(&event, cache, &signals));

        // ── Counter ↔ Phase fixed-point loop ────────────────────────────────
        // Counters and phases trigger each other, so loop until no new signals. The watermark makes each iteration
        // see only new signals (no double counting); event-based triggers (AbilityCast) only fire on the first pass.
        // Phases are idempotent. The cap guards circular definitions.

        const MAX_ITERATIONS: usize = 20;
        let skip_time_phases = cache.is_in_grace_window();

        let mut counter_seen = signals.len();
        signals.extend(counter::check_counter_increments(&event, cache, &signals));

        for iteration in 0..MAX_ITERATIONS {
            let watermark = signals.len();

            signals.extend(phase::check_ability_phase_transitions(&event, cache, &signals));
            signals.extend(phase::check_entity_phase_transitions(cache, &signals, event.timestamp));
            if !skip_time_phases {
                signals.extend(phase::check_time_phase_transitions(cache, event.timestamp));
            }

            signals.extend(phase::check_phase_end_triggers(&event, cache, &signals));

            let new_counter_signals =
                counter::check_counter_signal_triggers(cache, &signals[counter_seen..], event.timestamp);
            counter_seen = signals.len();
            signals.extend(new_counter_signals);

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

        // After the fixed-point loop so phase/counter signals are visible
        mechanics::check_shield_triggers(&signals, cache);

        // After signal emission, for HP-based victory triggers
        mechanics::check_victory_trigger(Some(&event), &signals, event.timestamp, cache);

        // Grace-window events reach the tracker too; it keeps only trailing hits on the dead boss
        challenges::process_challenge_events(&event, cache);

        // ═══════════════════════════════════════════════════════════════════════
        // PHASE 3: Combat State Machine
        // ═══════════════════════════════════════════════════════════════════════

        let (combat_signals, was_accumulated) = lifecycle::advance_combat_state(&event, cache);
        signals.extend(combat_signals);
        if was_accumulated && !cache.shields.credits().is_empty() {
            let credits = cache.shields.credits().to_vec();
            let enc = cache.current_encounter_mut();
            enc.metrics.credit_shielding(&credits);
        }

        (signals, event, was_accumulated)
    }
}
