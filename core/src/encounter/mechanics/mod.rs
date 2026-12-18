//! Where the boss is in its definition: phase, counters, effect stacks,
//! boss shields and the conditions that read them

mod boss_shields;
mod conditions;
pub mod counter;
mod events;
pub mod phase;
mod timer_events;
mod victory;

use chrono::NaiveDateTime;
use hashbrown::HashMap;

use crate::dsl::{CounterCondition, CounterDefinition};
use crate::game_data::Difficulty;

pub use boss_shields::{activate_shield, check_shield_triggers};
pub use conditions::{
    evaluate_condition, evaluate_conditions, evaluate_merged_conditions, evaluate_merged_conditions_with_timer_snapshot,
};
pub use events::handle_boss_hp_and_phases;
pub use phase::{refresh_eval_caches, set_phase};
pub use timer_events::react_to_timer_events;
pub use victory::check_victory_trigger;

#[derive(Debug, Clone, Default)]
pub struct MechanicsState {
    /// Current phase ID (e.g., "walker_1", "kephess_2", "burn")
    pub current_phase: Option<String>,
    /// Previous phase ID (for preceded_by checks)
    pub previous_phase: Option<String>,
    /// When the current phase started
    pub phase_started_at: Option<NaiveDateTime>,
    /// Phases in entry order with combat seconds (History tab pull progress)
    pub phases_seen: Vec<(String, f32)>,
    /// Counter values
    pub counters: HashMap<String, u32>,
    /// Per-entity effect stack counts: effect_id → (entity_id → stack_count).
    /// Used by counters with `track_effect_stacks` config.
    pub effect_stacks: HashMap<i64, HashMap<i64, u8>>,
    /// Active boss shields: (npc_log_id, entity_name, shield_def_index) → (remaining, effective_total).
    /// Keyed by entity name as well so two entity definitions with the same shield
    /// slot index (e.g. "Melee Add" slot 0 and "Ranged Add" slot 0) stay independent.
    pub boss_shields: HashMap<(i64, String, usize), (i64, i64)>,
    /// Remaining seconds of active timers by definition_id, for
    /// `timer_time_remaining` conditions. Written by TimerManager before each
    /// signal dispatch cycle; an absent entry means the timer is not active.
    pub timer_remaining: HashMap<String, f32>,
    /// Per-phase "evaluate this phase?" mask for the active boss, folding the
    /// static `enabled` flag and the difficulty gate. Rebuilt only when the
    /// active boss or difficulty changes.
    pub(in crate::encounter) phase_eval_mask: Vec<bool>,
    pub(in crate::encounter) phase_eval_mask_sig: (Option<usize>, Option<Difficulty>),
}

impl MechanicsState {
    // ─── Phases ─────────────────────────────────────────────────────────────

    /// Get the current phase ID
    pub fn phase(&self) -> Option<&str> {
        self.current_phase.as_deref()
    }

    /// Get how long we've been in the current phase (in seconds)
    pub fn phase_duration_secs(&self, current_time: NaiveDateTime) -> f32 {
        self.phase_started_at
            .map(|start| (current_time - start).num_milliseconds() as f32 / 1000.0)
            .unwrap_or(0.0)
    }

    /// Check if currently in a specific phase
    pub fn is_in_phase(&self, phase_id: &str) -> bool {
        self.current_phase.as_deref() == Some(phase_id)
    }

    /// Check if currently in any of the specified phases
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

    /// Whether phase `idx` of the active boss should be evaluated this encounter
    /// (folds the static `enabled` flag and the difficulty gate, precomputed in
    /// [`Self::refresh_eval_caches`]). Falls back to `true` if the mask hasn't
    /// been built for this index yet.
    pub fn phase_eval_active(&self, idx: usize) -> bool {
        self.phase_eval_mask.get(idx).copied().unwrap_or(true)
    }

    // ─── Counters ───────────────────────────────────────────────────────────

    /// Increment a counter and return the new value
    pub fn increment_counter(&mut self, counter_id: &str) -> u32 {
        let count = self.counters.entry(counter_id.to_string()).or_insert(0);
        *count += 1;
        *count
    }

    /// Modify a counter (increment, decrement, or set_value)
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

    /// Get the current value of a counter
    pub fn get_counter(&self, counter_id: &str) -> u32 {
        self.counters.get(counter_id).copied().unwrap_or(0)
    }

    /// Set a counter to a specific value
    pub fn set_counter(&mut self, counter_id: &str, value: u32) {
        self.counters.insert(counter_id.to_string(), value);
    }

    /// Reset multiple counters to their initial values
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

    /// Reset all counters
    pub fn reset_all_counters(&mut self) {
        self.counters.clear();
    }

    /// Check a counter condition
    pub fn check_counter_condition(&self, cond: &CounterCondition) -> bool {
        let value = self.get_counter(&cond.counter_id);
        cond.operator.evaluate(value, cond.value)
    }

    // ─── Effect stacks ──────────────────────────────────────────────────────

    /// Update the stack count for an effect on a specific entity.
    pub fn update_effect_stacks(&mut self, effect_id: i64, entity_id: i64, stacks: u8) {
        self.effect_stacks
            .entry(effect_id)
            .or_default()
            .insert(entity_id, stacks);
    }

    /// Remove the stack entry for an effect on a specific entity (effect was removed).
    pub fn remove_effect_stacks(&mut self, effect_id: i64, entity_id: i64) {
        if let Some(entities) = self.effect_stacks.get_mut(&effect_id) {
            entities.remove(&entity_id);
            if entities.is_empty() {
                self.effect_stacks.remove(&effect_id);
            }
        }
    }

    /// Get all entities' stack counts for a specific effect.
    pub fn get_effect_stacks(&self, effect_id: i64) -> Option<&HashMap<i64, u8>> {
        self.effect_stacks.get(&effect_id)
    }

    /// Clear all effect stack state (on combat end).
    pub fn clear_effect_stacks(&mut self) {
        self.effect_stacks.clear();
    }

    // ─── Boss shields ───────────────────────────────────────────────────────

    /// Deactivate a specific boss shield by NPC instance and entity definition name.
    pub fn deactivate_shield(&mut self, npc_log_id: i64, entity_name: &str, shield_idx: usize) {
        self.boss_shields
            .remove(&(npc_log_id, entity_name.to_string(), shield_idx));
    }

    /// Absorb damage across all active shields for a given NPC instance.
    /// Decrements remaining HP and removes depleted shields.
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

    /// Replace the timer remaining snapshot with a fresh one.
    /// Called by the parser before dispatching signals so conditions see current timer state.
    /// Takes `&self` (not `&mut self`) because this uses interior mutability via RefCell,
    /// allowing the timer manager to refresh the snapshot mid-processing through the
    /// immutable `&CombatEncounter` reference provided by the SignalHandler trait.
    pub fn update_timer_snapshot(&mut self, snapshot: HashMap<String, f32>) {
        self.timer_remaining = snapshot;
    }
}
