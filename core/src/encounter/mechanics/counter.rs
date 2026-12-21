//! Counter increment and trigger checking logic.
//!
//! Counters track occurrences during boss encounters (e.g., add spawns, ability casts).
//! This module handles detecting when counters should increment based on game events.
//!
//! Counters can operate in two modes:
//! - **Manual triggers**: increment_on/decrement_on/reset_on fire on matching events
//! - **Effect stack tracking**: automatically tracks the stack count of a specified effect
//!
//! All trigger matching delegates to the unified functions in `trigger_eval`
//! to ensure consistent behavior across timers, phases, and counters.

use baras_types::{EffectStackConfig, StackAggregation};
use chrono::NaiveDateTime;

use crate::combat_log::{CombatEvent, EntityType};
use crate::dsl::{CounterDefinition, EntityFilterMatching, Trigger};
use crate::encounter::CombatEncounter;
use crate::state::SessionCache;

use crate::signal_processor::GameSignal;
use crate::signal_processor::trigger_eval::{self, FilterContext};

/// What a fired counter trigger does
#[derive(Clone, Copy)]
enum CounterOp {
    /// `increment_on`: +1, or −1 / `set_value` as the counter is configured
    Increment,
    /// `decrement_on`
    Decrement,
    /// `reset_on`: back to `initial_value`
    Reset,
}

fn counter_changed(
    counter: &CounterDefinition,
    old_value: u32,
    new_value: u32,
    timestamp: NaiveDateTime,
) -> GameSignal {
    GameSignal::CounterChanged {
        counter_id: counter.id.clone(),
        old_value,
        new_value,
        timestamp,
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Trigger Counter Evaluation
// ═══════════════════════════════════════════════════════════════════════════

/// Check for counter increments/decrements based on the raw combat event AND accumulated signals.
///
/// Called once per event at the start of the counter↔phase evaluation loop.
pub fn check_counter_increments(
    event: &CombatEvent,
    cache: &mut SessionCache,
    current_signals: &[GameSignal],
) -> Vec<GameSignal> {
    apply_fired_triggers(cache, event.timestamp, |trigger, ctx| {
        trigger_eval::check_event_trigger(trigger, event, Some(ctx))
            || trigger_eval::check_signal_trigger(trigger, current_signals, ctx)
    })
}

/// Check for counter increments/decrements based on NEW signals only (no event matching).
///
/// Called on each iteration of the counter↔phase fixed-point loop with only the
/// signals produced since the last watermark, so nothing is counted twice.
pub fn check_counter_signal_triggers(
    cache: &mut SessionCache,
    new_signals: &[GameSignal],
    timestamp: NaiveDateTime,
) -> Vec<GameSignal> {
    if new_signals.is_empty() {
        return Vec::new();
    }
    apply_fired_triggers(cache, timestamp, |trigger, ctx| {
        trigger_eval::check_signal_trigger(trigger, new_signals, ctx)
    })
}

/// Check for counter changes triggered by timer events (expires/starts/cancels).
/// Called after TimerManager processes signals to handle timer→counter triggers.
pub fn check_counter_timer_triggers(
    expired_timer_ids: &[String],
    started_timer_ids: &[String],
    canceled_timer_ids: &[String],
    cache: &mut SessionCache,
    timestamp: NaiveDateTime,
) -> Vec<GameSignal> {
    if expired_timer_ids.is_empty() && started_timer_ids.is_empty() && canceled_timer_ids.is_empty() {
        return Vec::new();
    }
    apply_fired_triggers(cache, timestamp, |trigger, _| {
        trigger_eval::check_timer_trigger(trigger, expired_timer_ids, started_timer_ids, canceled_timer_ids)
    })
}

/// Evaluate the triggers of every trigger-driven counter, then apply the fired ones
/// in order (increment, decrement, reset per counter). Triggers never read counter
/// values, so evaluating them all before applying any gives the same result.
fn apply_fired_triggers(
    cache: &mut SessionCache,
    timestamp: NaiveDateTime,
    fires: impl Fn(&Trigger, &FilterContext) -> bool,
) -> Vec<GameSignal> {
    let local_player_id = Some(cache.player.id).filter(|&id| id != 0);
    let enc = cache.current_encounter();
    let definitions = enc.boss_definitions_arc();
    let Some(def) = enc.active_boss_idx().and_then(|idx| definitions.get(idx)) else {
        return Vec::new();
    };
    let ctx = FilterContext::of(enc, local_player_id);

    let mut fired = Vec::new();
    for counter in def
        .counters
        .iter()
        .filter(|c| c.enabled && c.track_effect_stacks.is_none())
    {
        let triggers = [
            (Some(&counter.increment_on), CounterOp::Increment),
            (counter.decrement_on.as_ref(), CounterOp::Decrement),
            (Some(&counter.reset_on), CounterOp::Reset),
        ];
        for (trigger, op) in triggers {
            if let Some(trigger) = trigger
                && fires(trigger, &ctx)
            {
                fired.push((counter, op));
            }
        }
    }
    if fired.is_empty() {
        return Vec::new();
    }

    let mechanics = &mut cache.current_encounter_mut().mechanics;
    fired
        .into_iter()
        .filter_map(|(counter, op)| {
            let (old_value, new_value) = match op {
                CounterOp::Increment => mechanics.modify_counter(&counter.id, counter.decrement, counter.set_value),
                CounterOp::Decrement => mechanics.modify_counter(&counter.id, true, None),
                CounterOp::Reset => (
                    mechanics.replace_counter(&counter.id, counter.initial_value)?,
                    counter.initial_value,
                ),
            };
            Some(counter_changed(counter, old_value, new_value, timestamp))
        })
        .collect()
}

// ═══════════════════════════════════════════════════════════════════════════
// Effect Stack Counter Evaluation
// ═══════════════════════════════════════════════════════════════════════════

/// Check for effect stack counter updates based on effect-related signals.
///
/// For counters with `track_effect_stacks` config, this:
/// 1. Updates per-entity effect stack state from EffectApplied/EffectChargesChanged/EffectRemoved
/// 2. Aggregates across entities matching the target filter
/// 3. Emits CounterChanged if the aggregated value changed
///
/// Called after effect signals are emitted, before the counter↔phase fixed-point loop.
pub fn check_effect_stack_counters(
    cache: &mut SessionCache,
    signals: &[GameSignal],
    timestamp: NaiveDateTime,
) -> Vec<GameSignal> {
    let local_player_id = Some(cache.player.id).filter(|&id| id != 0);
    let definitions = cache.current_encounter().boss_definitions_arc();
    let Some(def) = cache
        .current_encounter()
        .active_boss_idx()
        .and_then(|idx| definitions.get(idx))
    else {
        return Vec::new();
    };
    let stack_counters: Vec<(&CounterDefinition, &EffectStackConfig)> = def
        .counters
        .iter()
        .filter(|c| c.enabled)
        .filter_map(|c| Some((c, c.track_effect_stacks.as_ref()?)))
        .collect();
    if stack_counters.is_empty() {
        return Vec::new();
    }

    // First pass: update per-entity stack state from signals (stacks None = removed)
    let mechanics = &mut cache.current_encounter_mut().mechanics;
    let mut state_changed = false;
    for signal in signals {
        let (effect_id, effect_name, target_id, stacks) = match signal {
            GameSignal::EffectApplied {
                effect_id,
                effect_name,
                target_id,
                charges,
                ..
            } => (*effect_id, *effect_name, *target_id, Some(charges.unwrap_or(1))),
            GameSignal::EffectChargesChanged {
                effect_id,
                effect_name,
                target_id,
                charges,
                ..
            } => (*effect_id, *effect_name, *target_id, Some(*charges)),
            GameSignal::EffectRemoved {
                effect_id,
                effect_name,
                target_id,
                ..
            } => (*effect_id, *effect_name, *target_id, None),
            _ => continue,
        };
        let name = crate::context::resolve(effect_name);
        let tracked = stack_counters
            .iter()
            .any(|(_, config)| config.effects.iter().any(|s| s.matches(effect_id as u64, Some(name))));
        if !tracked {
            continue;
        }
        match stacks {
            Some(stacks) => mechanics.update_effect_stacks(effect_id, target_id, stacks),
            None => mechanics.remove_effect_stacks(effect_id, target_id),
        }
        state_changed = true;
    }
    if !state_changed {
        return Vec::new();
    }

    // Second pass: aggregate, then update counter values
    let enc = cache.current_encounter();
    let ctx = FilterContext::of(enc, local_player_id);
    let aggregated: Vec<(&CounterDefinition, u32)> = stack_counters
        .iter()
        .map(|&(counter, config)| (counter, aggregate_effect_stacks(enc, config, &ctx)))
        .collect();

    let mechanics = &mut cache.current_encounter_mut().mechanics;
    aggregated
        .into_iter()
        .filter_map(|(counter, value)| {
            let old_value = mechanics.replace_counter(&counter.id, value)?;
            Some(counter_changed(counter, old_value, value, timestamp))
        })
        .collect()
}

/// Aggregate effect stacks across entities matching the target filter.
fn aggregate_effect_stacks(enc: &CombatEncounter, config: &EffectStackConfig, ctx: &FilterContext) -> u32 {
    let roster = &enc.roster;
    let stacks = enc
        .mechanics
        .effect_stacks
        .iter()
        // By ID only: the effect name is not stored with the stacks
        .filter(|(effect_id, _)| config.effects.iter().any(|s| s.matches(**effect_id as u64, None)))
        .flat_map(|(_, entity_stacks)| entity_stacks.iter())
        .filter(|&(&entity_id, _)| {
            let (entity_type, entity_name, npc_id) = if let Some(p) = roster.players.get(&entity_id) {
                (EntityType::Player, p.name, 0)
            } else if let Some(n) = roster.npcs.get(&entity_id) {
                (EntityType::Npc, n.name, n.class_id)
            } else {
                (EntityType::Npc, Default::default(), 0)
            };
            config.target.matches(
                ctx.entities,
                entity_id,
                entity_type,
                entity_name,
                npc_id,
                ctx.local_player_id,
                ctx.current_target_id,
                ctx.boss_entity_ids,
                ctx.pvp_factions.as_deref(),
            )
        })
        .map(|(_, &stacks)| stacks as u32);

    match config.aggregation {
        StackAggregation::Max => stacks.max().unwrap_or(0),
        StackAggregation::Sum => stacks.sum(),
        StackAggregation::Min => stacks.min().unwrap_or(0),
    }
}
