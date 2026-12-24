mod boss_shields;
mod conditions;
pub mod counter;
mod events;
pub mod phase;
mod timer_events;
mod victory;

use chrono::NaiveDateTime;
use hashbrown::HashMap;

use crate::context::IStr;
use crate::dsl::{CounterCondition, CounterDefinition};
use crate::game_data::Difficulty;

pub use boss_shields::{activate_shield, check_shield_triggers};
pub use conditions::{
    evaluate_condition, evaluate_conditions, evaluate_merged_conditions, evaluate_merged_conditions_with_timer_snapshot,
};
pub use events::handle_boss_hp_and_phases;
pub use phase::{refresh_eval_caches, set_phase};
pub(crate) use timer_events::react_to_time;
pub use timer_events::{TimerEvents, react_to_timer_events};
pub use victory::check_victory_trigger;

#[derive(Debug, Clone, Default)]
pub struct MechanicsState {
    /// e.g. "walker_1", "kephess_2", "burn"
    pub current_phase: Option<String>,
    /// For preceded_by checks
    pub previous_phase: Option<String>,
    pub phase_started_at: Option<NaiveDateTime>,
    /// In entry order with combat seconds (History tab pull progress)
    pub phases_seen: Vec<(String, f32)>,
    pub counters: HashMap<String, u32>,
    /// effect_id → (effect name, entity_id → stack_count), for `track_effect_stacks` counters
    pub effect_stacks: HashMap<i64, (IStr, HashMap<i64, u8>)>,
    /// (npc_log_id, entity_name, shield_def_index) → (remaining, effective_total). The entity name keeps "Melee Add"
    /// slot 0 and "Ranged Add" slot 0 independent.
    pub boss_shields: HashMap<(i64, String, usize), (i64, i64)>,
    /// Written by TimerManager before each signal dispatch; absent = timer not active.
    pub timer_remaining: HashMap<String, f32>,
    /// Folds the static `enabled` flag and the difficulty gate; rebuilt only when the active boss or difficulty
    /// changes.
    pub(in crate::encounter) phase_eval_mask: Vec<bool>,
    pub(in crate::encounter) phase_eval_mask_sig: (Option<usize>, Option<Difficulty>),
}

impl MechanicsState {
    // ─── Phases ─────────────────────────────────────────────────────────────

    pub fn phase(&self) -> Option<&str> {
        self.current_phase.as_deref()
    }

    pub fn phase_duration_secs(&self, current_time: NaiveDateTime) -> f32 {
        self.phase_started_at
            .map(|start| (current_time - start).num_milliseconds() as f32 / 1000.0)
            .unwrap_or(0.0)
    }

    pub fn is_in_any_phase(&self, phase_ids: &[String]) -> bool {
        if phase_ids.is_empty() {
            return true;
        }
        if let Some(current) = &self.current_phase {
            phase_ids.iter().any(|p| p == current)
        } else {
            false
        }
    }

    /// Falls back to `true` if the mask hasn't been built for this index yet.
    pub fn phase_eval_active(&self, idx: usize) -> bool {
        self.phase_eval_mask.get(idx).copied().unwrap_or(true)
    }

    // ─── Counters ───────────────────────────────────────────────────────────

    /// Returns (old_value, new_value)
    pub fn modify_counter(&mut self, counter_id: &str, decrement: bool, set_value: Option<u32>) -> (u32, u32) {
        let old_value = self.get_counter(counter_id);
        let new_value = if let Some(val) = set_value {
            val
        } else if decrement {
            old_value.saturating_sub(1)
        } else {
            old_value + 1
        };
        self.counters.insert(counter_id.to_string(), new_value);
        (old_value, new_value)
    }

    pub fn get_counter(&self, counter_id: &str) -> u32 {
        self.counters.get(counter_id).copied().unwrap_or(0)
    }

    pub fn replace_counter(&mut self, counter_id: &str, value: u32) -> Option<u32> {
        let old_value = self.get_counter(counter_id);
        (old_value != value).then(|| {
            self.counters.insert(counter_id.to_string(), value);
            old_value
        })
    }

    pub fn reset_counters_to_initial(&mut self, counter_ids: &[String], definitions: &[CounterDefinition]) {
        for id in counter_ids {
            let initial = definitions
                .iter()
                .find(|d| d.id == *id)
                .map(|d| d.initial_value)
                .unwrap_or(0);
            self.counters.insert(id.clone(), initial);
        }
    }

    pub fn check_counter_condition(&self, cond: &CounterCondition) -> bool {
        let value = self.get_counter(&cond.counter_id);
        cond.operator.evaluate(value, cond.value)
    }

    // ─── Effect stacks ──────────────────────────────────────────────────────

    pub fn update_effect_stacks(&mut self, effect_id: i64, effect_name: IStr, entity_id: i64, stacks: u8) {
        self.effect_stacks
            .entry(effect_id)
            .or_insert_with(|| (effect_name, HashMap::new()))
            .1
            .insert(entity_id, stacks);
    }

    pub fn remove_effect_stacks(&mut self, effect_id: i64, entity_id: i64) {
        if let Some((_, entities)) = self.effect_stacks.get_mut(&effect_id) {
            entities.remove(&entity_id);
            if entities.is_empty() {
                self.effect_stacks.remove(&effect_id);
            }
        }
    }

    // ─── Boss shields ───────────────────────────────────────────────────────

    pub fn deactivate_shield(&mut self, npc_log_id: i64, entity_name: &str, shield_idx: usize) {
        self.boss_shields
            .remove(&(npc_log_id, entity_name.to_string(), shield_idx));
    }

    pub fn absorb_shield_damage(&mut self, npc_log_id: i64, amount: i64) {
        let keys: Vec<(i64, String, usize)> = self
            .boss_shields
            .keys()
            .filter(|(id, _, _)| *id == npc_log_id)
            .cloned()
            .collect();

        for key in keys {
            if let Some((remaining, _total)) = self.boss_shields.get_mut(&key) {
                *remaining = (*remaining - amount).max(0);
                if *remaining == 0 {
                    self.boss_shields.remove(&key);
                }
            }
        }
    }

    // ─── Timer snapshot ─────────────────────────────────────────────────────

    pub fn update_timer_snapshot(&mut self, snapshot: HashMap<String, f32>) {
        self.timer_remaining = snapshot;
    }
}
