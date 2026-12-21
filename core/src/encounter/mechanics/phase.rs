//! Phase transition logic for boss encounters.
//!
//! Phases represent distinct stages of a boss fight (e.g., "Walker 1", "Burn Phase").
//! This module handles detecting phase transitions based on various triggers.
//!
//! All trigger matching delegates to the unified functions in `trigger_eval`
//! to ensure consistent behavior across timers, phases, and counters.

use std::sync::Arc;

use chrono::NaiveDateTime;

use crate::combat_log::CombatEvent;
use crate::dsl::{LoadedBoss, PhaseDefinitionExt, Trigger, TriggerExt};
use crate::encounter::CombatEncounter;
use crate::state::SessionCache;

use super::evaluate_merged_conditions;

use crate::signal_processor::GameSignal;
use crate::signal_processor::trigger_eval::{self, FilterContext};

/// How a scan decides a phase is enabled for the current difficulty
#[derive(Clone, Copy)]
enum PhaseGate {
    /// The mask from `refresh_eval_caches`, built after Phase 1 of each event
    Precomputed,
    /// `is_active_for` on the spot: the HP check runs in Phase 1, before the mask
    /// is rebuilt for a boss detected on the same event
    Live,
}

/// A matched phase start, found under an immutable borrow and applied after
struct Transition {
    definitions: Arc<Vec<LoadedBoss>>,
    def_idx: usize,
    phase_idx: usize,
    /// The phase being left
    old_phase: Option<String>,
}

/// The first phase (in definition order) that may start now and whose start
/// trigger `fires`. Skips the current phase, phases off for this difficulty, an
/// unmet `preceded_by`, and unmet conditions.
fn find_transition(
    cache: &SessionCache,
    gate: PhaseGate,
    fires: impl Fn(&Trigger, &FilterContext) -> bool,
) -> Option<Transition> {
    let enc = cache.current_encounter();
    let def_idx = enc.active_boss_idx()?;
    let definitions = enc.boss_definitions_arc();
    let def = definitions.get(def_idx)?;
    if def.phases.is_empty() {
        return None;
    }
    let filter_ctx = FilterContext::of(enc, Some(cache.player.id).filter(|&id| id != 0));
    let mechanics = &enc.mechanics;
    let last_phase = mechanics.current_phase.as_ref().or(mechanics.previous_phase.as_ref());

    let phase_idx = def.phases.iter().enumerate().position(|(idx, phase)| {
        let active = match gate {
            PhaseGate::Precomputed => mechanics.phase_eval_active(idx),
            PhaseGate::Live => phase.is_active_for(enc.ident.difficulty),
        };
        active
            && mechanics.current_phase.as_ref() != Some(&phase.id)
            && phase
                .preceded_by
                .as_ref()
                .is_none_or(|required| last_phase == Some(required))
            && evaluate_merged_conditions(enc, &phase.conditions, &[], phase.counter_condition.as_ref())
            && fires(&phase.start_trigger, &filter_ctx)
    })?;

    Some(Transition {
        old_phase: mechanics.current_phase.clone(),
        definitions: Arc::clone(&definitions),
        def_idx,
        phase_idx,
    })
}

/// Enter the matched phase and build its signals. A `PhaseEndTriggered` for the
/// phase being left is skipped when `current_signals` already holds one.
fn apply_transition(
    cache: &mut SessionCache,
    transition: Option<Transition>,
    timestamp: NaiveDateTime,
    current_signals: &[GameSignal],
) -> Vec<GameSignal> {
    let Some(Transition {
        definitions,
        def_idx,
        phase_idx,
        old_phase,
    }) = transition
    else {
        return Vec::new();
    };
    let def = &definitions[def_idx];
    let phase = &def.phases[phase_idx];

    let enc = cache.current_encounter_mut();
    set_phase(enc, &phase.id, timestamp);
    enc.mechanics
        .reset_counters_to_initial(&phase.resets_counters, &def.counters);
    enc.challenges.set_phase(&phase.id, timestamp);

    let mut signals = Vec::new();
    if let Some(ref ended) = old_phase
        && !has_phase_end(current_signals, ended)
    {
        signals.push(GameSignal::PhaseEndTriggered {
            phase_id: ended.clone(),
            timestamp,
        });
    }
    signals.push(GameSignal::PhaseChanged {
        boss_id: def.id.clone(),
        old_phase,
        new_phase: phase.id.clone(),
        timestamp,
    });
    signals
}

/// Whether `signals` already hold a `PhaseEndTriggered` for this phase
fn has_phase_end(signals: &[GameSignal], ended: &str) -> bool {
    signals
        .iter()
        .any(|s| matches!(s, GameSignal::PhaseEndTriggered { phase_id, .. } if phase_id == ended))
}

/// The current phase and its end trigger, if it has one
fn current_end_trigger(enc: &CombatEncounter) -> Option<(&String, &Trigger)> {
    let phase_id = enc.mechanics.current_phase.as_ref()?;
    let phase = enc
        .active_boss_definition()?
        .phases
        .iter()
        .find(|p| &p.id == phase_id)?;
    Some((phase_id, phase.end_trigger.as_ref()?))
}

// ═══════════════════════════════════════════════════════════════════════════
// Phase Transition Checks
// ═══════════════════════════════════════════════════════════════════════════

/// Check for phase transitions based on HP changes.
pub fn check_hp_phase_transitions(
    cache: &mut SessionCache,
    old_hp: f32,
    new_hp: f32,
    npc_id: i64,
    entity_name: &str,
    timestamp: NaiveDateTime,
) -> Vec<GameSignal> {
    let found = find_transition(cache, PhaseGate::Live, |trigger, ctx| {
        trigger.matches_boss_hp_below(ctx.entities, npc_id, entity_name, old_hp, new_hp)
            || trigger.matches_boss_hp_above(ctx.entities, npc_id, entity_name, old_hp, new_hp)
    });
    apply_transition(cache, found, timestamp, &[])
}

/// Check for phase transitions based on ability/effect events.
pub fn check_ability_phase_transitions(
    event: &CombatEvent,
    cache: &mut SessionCache,
    current_signals: &[GameSignal],
) -> Vec<GameSignal> {
    let found = find_transition(cache, PhaseGate::Precomputed, |trigger, ctx| {
        trigger_eval::check_event_trigger(trigger, event, Some(ctx))
            || trigger_eval::check_signal_trigger(trigger, current_signals, ctx)
    });
    apply_transition(cache, found, event.timestamp, current_signals)
}

/// Check for phase transitions based on entity signals (NpcAppears, EntityDeath, etc.).
pub fn check_entity_phase_transitions(
    cache: &mut SessionCache,
    current_signals: &[GameSignal],
    timestamp: NaiveDateTime,
) -> Vec<GameSignal> {
    let found = find_transition(cache, PhaseGate::Precomputed, |trigger, ctx| {
        trigger_eval::check_signal_trigger(trigger, current_signals, ctx)
    });
    apply_transition(cache, found, timestamp, current_signals)
}

/// Check for phase transitions based on combat time (TimeElapsed triggers).
pub fn check_time_phase_transitions(cache: &mut SessionCache, timestamp: NaiveDateTime) -> Vec<GameSignal> {
    // First: update combat time (requires mutable borrow).
    // Only update when in combat so we don't advance the clock before
    // CombatStarted fires. No boss gate — TimeElapsed triggers on timers
    // should work from combat start, not boss detection.
    let (old_time, new_time) = {
        let enc = cache.current_encounter_mut();
        if !matches!(enc.lifecycle.state, crate::encounter::EncounterState::InCombat) {
            return Vec::new();
        }
        enc.lifecycle.update_combat_time(timestamp)
    };

    if new_time <= old_time {
        return Vec::new();
    }

    // Phase transitions DO require an active boss (phases are boss-specific)
    let found = find_transition(cache, PhaseGate::Precomputed, |trigger, _| {
        trigger.matches_time_elapsed(old_time, new_time)
    });
    apply_transition(cache, found, timestamp, &[])
}

/// Check for phase transitions triggered by timer events (expires/starts).
/// Called after TimerManager processes signals to handle timer→phase triggers.
///
/// This is the phase-system counterpart to `check_counter_timer_triggers()`.
pub fn check_timer_phase_transitions(
    expired_timer_ids: &[String],
    started_timer_ids: &[String],
    canceled_timer_ids: &[String],
    cache: &mut SessionCache,
    timestamp: NaiveDateTime,
) -> Vec<GameSignal> {
    if expired_timer_ids.is_empty() && started_timer_ids.is_empty() && canceled_timer_ids.is_empty() {
        return Vec::new();
    }
    let timer_fires = |trigger: &Trigger| {
        trigger_eval::check_timer_trigger(trigger, expired_timer_ids, started_timer_ids, canceled_timer_ids)
    };

    // Start triggers first, then the end trigger of the phase now current
    let found = find_transition(cache, PhaseGate::Live, |trigger, _| timer_fires(trigger));
    let mut signals = apply_transition(cache, found, timestamp, &[]);

    if let Some((phase_id, end_trigger)) = current_end_trigger(cache.current_encounter())
        && timer_fires(end_trigger)
    {
        signals.push(GameSignal::PhaseEndTriggered {
            phase_id: phase_id.clone(),
            timestamp,
        });
    }
    signals
}

/// Check if the current phase's end_trigger fired.
/// Emits PhaseEndTriggered signal which other phases can use as a start_trigger.
///
/// Deduplicates: if a PhaseEndTriggered signal for this phase already exists in
/// `current_signals`, we skip emission to prevent duplicates when this function
/// is called multiple times per event (before and inside the fixed-point loop).
pub fn check_phase_end_triggers(
    event: &CombatEvent,
    cache: &SessionCache,
    current_signals: &[GameSignal],
) -> Vec<GameSignal> {
    let enc = cache.current_encounter();
    let Some((phase_id, end_trigger)) = current_end_trigger(enc) else {
        return Vec::new();
    };
    if has_phase_end(current_signals, phase_id) {
        return Vec::new();
    }

    let filter_ctx = FilterContext::of(enc, Some(cache.player.id).filter(|&id| id != 0));
    if trigger_eval::check_event_trigger(end_trigger, event, Some(&filter_ctx))
        || trigger_eval::check_signal_trigger(end_trigger, current_signals, &filter_ctx)
    {
        return vec![GameSignal::PhaseEndTriggered {
            phase_id: phase_id.clone(),
            timestamp: event.timestamp,
        }];
    }
    Vec::new()
}

/// Set the current phase with timestamp
pub fn set_phase(enc: &mut CombatEncounter, phase_id: &str, timestamp: NaiveDateTime) {
    enc.mechanics.previous_phase = enc.mechanics.current_phase.take();
    enc.mechanics.current_phase = Some(phase_id.to_string());
    enc.mechanics.phase_started_at = Some(timestamp);
    let secs = enc.lifecycle.combat_secs_at(timestamp);
    enc.mechanics.phases_seen.push((phase_id.to_string(), secs));
}

/// Refresh per-event evaluation caches (boss IDs + phase difficulty mask).
/// Called once per event after Phase 1 handlers (which may add NPCs or set
/// the active boss), before any phase/counter trigger evaluation. Both caches
/// rebuild only when their inputs actually change.
pub fn refresh_eval_caches(enc: &mut CombatEncounter) {
    enc.roster.refresh_boss_ids();

    // Phase eval mask: depends only on the active boss + difficulty.
    let sig = (enc.ident.active_boss_idx, enc.ident.difficulty);
    if sig != enc.mechanics.phase_eval_mask_sig {
        let mask: Vec<bool> = match enc.ident.active_boss_idx {
            Some(idx) => enc.ident.boss_definitions[idx]
                .phases
                .iter()
                .map(|phase| phase.is_active_for(enc.ident.difficulty))
                .collect(),
            None => Vec::new(),
        };
        enc.mechanics.phase_eval_mask = mask;
        enc.mechanics.phase_eval_mask_sig = sig;
    }
}
