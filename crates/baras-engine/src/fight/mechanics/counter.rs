use baras_types::{EffectStackConfig, StackAggregation};
use chrono::NaiveDateTime;

use crate::dsl::{CounterDefinition, Trigger};
use crate::fight::Fight;
use crate::fight::matching::EntityFilterMatching;
use crate::intern::empty_istr;
use crate::log::EntityKind;
use crate::session::Session;

use crate::fight::matching::trigger_eval::{self, FilterContext};
use crate::signal::{Party, Signal};

#[derive(Clone, Copy)]
enum CounterOp {
    /// +1, or −1 / `set_value` as the counter is configured
    Increment,
    Decrement,
    /// Back to `initial_value`
    Reset,
}

fn counter_changed(counter: &CounterDefinition, old_value: u32, new_value: u32, timestamp: NaiveDateTime) -> Signal {
    Signal::CounterChanged {
        counter_id: counter.id.clone(),
        old_value,
        new_value,
        timestamp,
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Trigger Counter Evaluation
// ═══════════════════════════════════════════════════════════════════════════

/// Each signal once, or it is counted twice: the counter↔phase loop passes only new ones.
pub fn check_counter_signal_triggers(
    cache: &mut Session,
    new_signals: &[Signal],
    timestamp: NaiveDateTime,
) -> Vec<Signal> {
    if new_signals.is_empty() {
        return Vec::new();
    }
    apply_fired_triggers(cache, timestamp, |trigger, ctx| {
        trigger_eval::check_signal_trigger(trigger, new_signals, ctx)
    })
}

/// Triggers never read counter values, so evaluating them all before applying any gives the same result.
fn apply_fired_triggers(
    cache: &mut Session,
    timestamp: NaiveDateTime,
    fires: impl Fn(&Trigger, &FilterContext) -> bool,
) -> Vec<Signal> {
    let local_player_id = cache.local_player_id();
    let enc = cache.current_fight();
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

    let mechanics = &mut cache.current_fight_mut().mechanics;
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
pub fn check_effect_stack_counters(cache: &mut Session, signals: &[Signal], timestamp: NaiveDateTime) -> Vec<Signal> {
    let local_player_id = cache.local_player_id();
    let definitions = cache.current_fight().boss_definitions_arc();
    let active_idx = cache.current_fight().active_boss_idx();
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
    let mechanics = &mut cache.current_fight_mut().mechanics;
    let mut state_changed = false;
    for signal in signals {
        let (effect_id, effect_name, target_id, stacks) = match signal {
            Signal::EffectApplied {
                effect_id,
                effect_name,
                target,
                charges,
                ..
            } => (*effect_id, *effect_name, target.id, Some(charges.unwrap_or(1))),
            Signal::EffectChargesChanged {
                effect_id,
                effect_name,
                target,
                charges,
                ..
            } => (*effect_id, *effect_name, target.id, Some(*charges)),
            Signal::EffectRemoved {
                effect_id,
                effect_name,
                target,
                ..
            } => (*effect_id, *effect_name, target.id, None),
            _ => continue,
        };
        let name = crate::intern::resolve(effect_name);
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
        .any(|s| matches!(s, Signal::BossEncounterDetected { .. }));
    if active_idx.is_none() || !(state_changed || detected) {
        return Vec::new();
    }

    let enc = cache.current_fight();
    let ctx = FilterContext::of(enc, local_player_id);
    let aggregated: Vec<(&CounterDefinition, u32)> = stack_counters
        .iter()
        .map(|&(counter, config)| (counter, aggregate_effect_stacks(enc, config, &ctx)))
        .collect();

    let mechanics = &mut cache.current_fight_mut().mechanics;
    aggregated
        .into_iter()
        .filter_map(|(counter, value)| {
            let old_value = mechanics.replace_counter(&counter.id, value)?;
            Some(counter_changed(counter, old_value, value, timestamp))
        })
        .collect()
}

fn aggregate_effect_stacks(enc: &Fight, config: &EffectStackConfig, ctx: &FilterContext) -> u32 {
    let roster = &enc.roster;
    let stacks = enc
        .mechanics
        .effect_stacks
        .iter()
        .filter(|(effect_id, (name, _))| {
            let name = crate::intern::resolve(*name);
            config.effects.iter().any(|s| s.matches(**effect_id as u64, Some(name)))
        })
        .flat_map(|(_, (_, entity_stacks))| entity_stacks.iter())
        .filter(|&(&entity_id, _)| {
            let (entity_type, name, npc_id) = if let Some(p) = roster.players.get(&entity_id) {
                (EntityKind::Player, p.name, 0)
            } else if let Some(n) = roster.npcs.get(&entity_id) {
                (EntityKind::Npc, n.name, n.npc_id)
            } else {
                (EntityKind::Npc, empty_istr(), 0)
            };
            let holder = Party {
                id: entity_id,
                npc_id,
                kind: entity_type,
                name,
            };
            config.target.matches(ctx, holder)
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
    use crate::intern::intern;

    #[test]
    fn effect_stacks_are_found_by_name() {
        let config: EffectStackConfig = toml::from_str("effects = [\"Test Stacks\"]").unwrap();
        let mut enc = Fight::new(0);
        enc.mechanics.update_effect_stacks(7, intern("Test Stacks"), 1, 3);
        enc.mechanics.update_effect_stacks(8, intern("Other"), 1, 9);

        assert_eq!(
            aggregate_effect_stacks(&enc, &config, &FilterContext::of(&enc, None)),
            3
        );
    }
}
