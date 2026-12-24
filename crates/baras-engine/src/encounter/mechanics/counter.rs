use baras_types::{EffectStackConfig, StackAggregation};
use chrono::NaiveDateTime;

use crate::combat_log::{CombatEvent, EntityType};
use crate::dsl::{CounterDefinition, Trigger};
use crate::encounter::CombatEncounter;
use crate::encounter::matching::EntityFilterMatching;
use crate::state::SessionCache;

use crate::encounter::matching::trigger_eval::{self, FilterContext};
use crate::signal_processor::GameSignal;

#[derive(Clone, Copy)]
enum CounterOp {
    /// +1, or −1 / `set_value` as the counter is configured
    Increment,
    Decrement,
    /// Back to `initial_value`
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

/// Called once per event at the start of the counter↔phase loop.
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

/// New signals only, on each iteration of the counter↔phase loop, so nothing is counted twice.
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

/// Triggers never read counter values, so evaluating them all before applying any gives the same result.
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

/// Called after effect signals are emitted, before the counter↔phase loop.
pub fn check_effect_stack_counters(
    cache: &mut SessionCache,
    signals: &[GameSignal],
    timestamp: NaiveDateTime,
) -> Vec<GameSignal> {
    let local_player_id = Some(cache.player.id).filter(|&id| id != 0);
    let definitions = cache.current_encounter().boss_definitions_arc();
    let active_idx = cache.current_encounter().active_boss_idx();
    // Before the boss is known, the stacks any boss of the area counts are kept for it: they can go up ahead of the
    // pull (Dash'Roode's sandstorm)
    let bosses = match active_idx {
        Some(idx) => definitions.get(idx..=idx),
        None => definitions.get(..),
    };
    let stack_counters: Vec<(&CounterDefinition, &EffectStackConfig)> = bosses
        .unwrap_or_default()
        .iter()
        .flat_map(|boss| boss.counters.iter())
        .filter(|c| c.enabled)
        .filter_map(|c| Some((c, c.track_effect_stacks.as_ref()?)))
        .collect();
    if stack_counters.is_empty() {
        return Vec::new();
    }

    // First pass: per-entity stack state (stacks None = removed)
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
            Some(stacks) => mechanics.update_effect_stacks(effect_id, effect_name, target_id, stacks),
            None => mechanics.remove_effect_stacks(effect_id, target_id),
        }
        state_changed = true;
    }
    let detected = signals
        .iter()
        .any(|s| matches!(s, GameSignal::BossEncounterDetected { .. }));
    if active_idx.is_none() || !(state_changed || detected) {
        return Vec::new();
    }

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

fn aggregate_effect_stacks(enc: &CombatEncounter, config: &EffectStackConfig, ctx: &FilterContext) -> u32 {
    let roster = &enc.roster;
    let stacks = enc
        .mechanics
        .effect_stacks
        .iter()
        .filter(|(effect_id, (name, _))| {
            let name = crate::context::resolve(*name);
            config.effects.iter().any(|s| s.matches(**effect_id as u64, Some(name)))
        })
        .flat_map(|(_, (_, entity_stacks))| entity_stacks.iter())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::intern;

    #[test]
    fn effect_stacks_are_found_by_name() {
        let config: EffectStackConfig = toml::from_str("effects = [\"Test Stacks\"]").unwrap();
        let mut enc = CombatEncounter::new(0);
        enc.mechanics.update_effect_stacks(7, intern("Test Stacks"), 1, 3);
        enc.mechanics.update_effect_stacks(8, intern("Other"), 1, 9);

        assert_eq!(
            aggregate_effect_stacks(&enc, &config, &FilterContext::of(&enc, None)),
            3
        );
    }
}
