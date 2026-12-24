use std::collections::HashMap;
use std::sync::Arc;

use crate::EntityFilter;
use crate::dsl::{ChallengeCondition, ChallengeDefinition, ChallengeMetric, EntityDefinition};
use crate::encounter::matching::{ChallengeConditionExt, ChallengeContext, ChallengeDefinitionExt, EntityInfo};
use crate::game_data::Difficulty;

use super::ChallengeOccurrence;
use baras_types::ChallengeColumns;

// ═══════════════════════════════════════════════════════════════════════════
// Challenge Value
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Default)]
pub struct ChallengeValue {
    pub id: String,
    pub name: String,

    /// Damage, healing, count, etc.
    pub value: i64,
    pub event_count: u32,

    /// entity_id → value
    pub by_player: HashMap<i64, i64>,

    /// Phase-scoped or total
    pub duration_secs: f32,

    /// For display filtering
    pub first_event_time: Option<chrono::NaiveDateTime>,

    /// Set when the phase starts, an HP threshold is crossed, or at encounter start for unconditional challenges
    pub activated_time: Option<chrono::NaiveDateTime>,

    /// While non-phase conditions (BossHpRange, Counter) are satisfied
    pub condition_active_secs: f32,
    pub condition_active_start: Option<chrono::NaiveDateTime>,
    pub per_occurrence: bool,

    /// Empty unless `per_occurrence`
    pub occurrences: Vec<ChallengeOccurrence>,

    // ─────────────────────────────────────────────────────────────────────────
    // Display Settings (copied from ChallengeDefinition)
    // ─────────────────────────────────────────────────────────────────────────
    pub enabled: bool,

    /// None = use overlay default
    pub color: Option<[u8; 4]>,
    pub columns: ChallengeColumns,
}

// ═══════════════════════════════════════════════════════════════════════════
// Challenge Tracker
// ═══════════════════════════════════════════════════════════════════════════

/// Lives on Encounter (not BossEncounterState) because challenge data persists with the encounter for history.
#[derive(Debug, Clone, Default)]
pub struct ChallengeTracker {
    definitions: Vec<ChallengeDefinition>,
    values: HashMap<String, ChallengeValue>,
    entities: Vec<EntityDefinition>,

    /// Shared so a `ChallengeContext` can hold them while the tracker is mutably borrowed
    boss_npc_ids: Arc<[i64]>,
    active: bool,
    phase_durations: HashMap<String, f32>,
    current_phase_start: Option<(String, chrono::NaiveDateTime)>,
    total_duration_secs: f32,

    /// And the phase running then; trailing hits on the dead boss extend both durations from here.
    finalized_at: Option<(chrono::NaiveDateTime, Option<String>)>,

    /// Values and phase durations as of `finalize`, for a pull whose verdict turns out to be a wipe
    at_exit: Option<(HashMap<String, ChallengeValue>, HashMap<String, f32>)>,

    /// Combat already ended at 0 HP; this is the Death line
    boss_death_logged: bool,

    /// challenge_id → (entity_id → max_charges); flushed on REMOVEEFFECT or encounter end.
    pending_stacks: HashMap<String, HashMap<i64, i32>>,
}

impl ChallengeTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Challenges whose `difficulties` don't match are excluded entirely (no events, not in overlay or history).
    pub(crate) fn start(
        &mut self,
        challenges: Vec<ChallengeDefinition>,
        entities: Vec<EntityDefinition>,
        boss_npc_ids: Vec<i64>,
        timestamp: chrono::NaiveDateTime,
        current_difficulty: Option<&Difficulty>,
    ) {
        let challenges: Vec<ChallengeDefinition> = challenges
            .into_iter()
            .filter(|c| {
                c.difficulties.is_empty()
                    || current_difficulty.is_none_or(|d| c.difficulties.iter().any(|key| d.matches_config_key(key)))
            })
            .collect();
        self.definitions = challenges;
        self.entities = entities;
        self.boss_npc_ids = boss_npc_ids.into();
        self.values.clear();
        self.phase_durations.clear();
        self.current_phase_start = None;
        self.total_duration_secs = 0.0;
        self.finalized_at = None;
        self.at_exit = None;
        self.boss_death_logged = false;
        self.pending_stacks.clear();
        self.active = true;

        for def in &self.definitions {
            // Challenges without phase conditions are active from encounter start
            let activated_time = if def.has_phase_condition() {
                None
            } else {
                Some(timestamp)
            };

            self.values.insert(
                def.id.clone(),
                ChallengeValue {
                    id: def.id.clone(),
                    name: def.name.clone(),
                    value: 0,
                    event_count: 0,
                    by_player: HashMap::new(),
                    duration_secs: 0.0,
                    first_event_time: None,
                    activated_time,
                    condition_active_secs: 0.0,
                    condition_active_start: None,
                    enabled: def.enabled,
                    color: def.color,
                    columns: def.columns,
                    per_occurrence: def.per_occurrence,
                    occurrences: Vec::new(),
                },
            );
        }
    }

    pub fn stop(&mut self, timestamp: chrono::NaiveDateTime) -> Vec<ChallengeValue> {
        self.end_current_phase(timestamp);
        self.flush_all_pending_stacks();
        self.close_all_occurrences(timestamp);
        self.active = false;
        self.values.values().cloned().collect()
    }

    pub fn set_phase(&mut self, phase_id: &str, timestamp: chrono::NaiveDateTime) {
        self.end_current_phase(timestamp);
        self.current_phase_start = Some((phase_id.to_string(), timestamp));

        // Per-occurrence windows open on a listed phase and close on any other (a handoff between two listed phases
        // stays one window). No window opens after the kill.
        let can_open = self.finalized_at.is_none();
        for def in &self.definitions {
            let Some(phase_ids) = def.phase_ids() else {
                continue;
            };
            let Some(val) = self.values.get_mut(&def.id) else {
                continue;
            };
            if phase_ids.iter().any(|p| p == phase_id) {
                if val.activated_time.is_none() {
                    val.activated_time = Some(timestamp);
                }
                if can_open {
                    val.open_occurrence(timestamp);
                }
            } else {
                val.close_occurrence(timestamp);
            }
        }
    }

    fn end_current_phase(&mut self, timestamp: chrono::NaiveDateTime) {
        if let Some((phase_id, start_time)) = self.current_phase_start.take() {
            let duration = timestamp.signed_duration_since(start_time);
            let duration_secs = duration.num_milliseconds() as f32 / 1000.0;
            *self.phase_durations.entry(phase_id).or_insert(0.0) += duration_secs;
        }
    }

    fn close_all_occurrences(&mut self, timestamp: chrono::NaiveDateTime) {
        for val in self.values.values_mut() {
            val.close_occurrence(timestamp);
        }
    }

    pub fn phase_durations(&self) -> &HashMap<String, f32> {
        &self.phase_durations
    }

    pub fn finalize(&mut self, timestamp: chrono::NaiveDateTime, duration_secs: f32) {
        let phase = self.current_phase_start.as_ref().map(|(id, _)| id.clone());
        self.end_current_phase(timestamp);
        self.flush_all_pending_stacks();
        self.close_all_occurrences(timestamp);
        // A counter/HP window still open at the kill counts up to it; the start moves to the kill so trailing hits
        // extend it from there
        for val in self.values.values_mut() {
            if let Some(start) = val.condition_active_start.replace(timestamp) {
                val.condition_active_secs += secs_between(start, timestamp);
            } else {
                val.condition_active_start = None;
            }
        }
        self.total_duration_secs = duration_secs;
        self.finalized_at = Some((timestamp, phase));
        self.at_exit = Some((self.values.clone(), self.phase_durations.clone()));
    }

    /// Nothing after the end of a wipe counts
    pub(crate) fn drop_after_exit(&mut self) {
        if let Some((values, phase_durations)) = self.at_exit.take() {
            self.values = values;
            self.phase_durations = phase_durations;
        }
    }

    /// The fight went on after `finalize`: what it closed carries on as if there had been no exit.
    pub(crate) fn resume(&mut self) {
        let Some((end, phase)) = self.finalized_at.take() else {
            return;
        };
        self.at_exit = None;
        if let Some(phase) = phase {
            if let Some((_, next)) = &self.current_phase_start {
                *self.phase_durations.entry(phase).or_insert(0.0) += secs_between(end, *next);
            } else {
                self.current_phase_start = Some((phase, end));
            }
        }
        let current = self.current_phase_start.as_ref().map(|(id, _)| id);
        for def in &self.definitions {
            let Some(val) = self.values.get_mut(&def.id) else {
                continue;
            };
            let still_open = match def.phase_ids() {
                Some(ids) => current.is_some_and(|id| ids.contains(id)),
                None => val.condition_active_start.is_some(),
            };
            if still_open
                && let Some(o) = val.occurrences.last_mut()
                && o.end == Some(end)
            {
                o.end = None;
            }
        }
    }

    pub(crate) fn is_boss_death_logged(&self) -> bool {
        self.boss_death_logged
    }

    pub(crate) fn set_boss_death_logged(&mut self) {
        self.boss_death_logged = true;
    }

    pub fn extend_finalized(&mut self, timestamp: chrono::NaiveDateTime) {
        let Some((end, phase)) = &mut self.finalized_at else {
            return;
        };
        let delta = timestamp.signed_duration_since(*end).num_milliseconds() as f32 / 1000.0;
        if delta <= 0.0 {
            return;
        }
        let old_end = *end;
        *end = timestamp;
        self.total_duration_secs += delta;
        // Windows still open at the kill stretch to the trailing hit too
        for val in self.values.values_mut() {
            if let Some(start) = val.condition_active_start.replace(timestamp) {
                val.condition_active_secs += secs_between(start, timestamp);
            } else {
                val.condition_active_start = None;
            }
            if let Some(o) = val.occurrences.last_mut()
                && o.end == Some(old_end)
            {
                o.end = Some(timestamp);
            }
        }
        if let Some(phase) = phase {
            *self.phase_durations.entry(phase.clone()).or_insert(0.0) += delta;
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Phase-scoped challenges use cumulative phase time (burn1 20s + burn2 20s = 40s); others elapsed time from
    /// activation.
    fn calculate_duration(&self, val: &ChallengeValue, current_time: chrono::NaiveDateTime) -> f32 {
        let phase_ids = self
            .definitions
            .iter()
            .find(|d| d.id == val.id)
            .and_then(|d| d.phase_ids());

        if let Some(phase_ids) = phase_ids {
            let mut total: f32 = phase_ids.iter().filter_map(|pid| self.phase_durations.get(pid)).sum();

            if let Some((ref current_id, start_time)) = self.current_phase_start
                && phase_ids.iter().any(|pid| pid == current_id)
            {
                let elapsed = current_time.signed_duration_since(start_time);
                total += (elapsed.num_milliseconds() as f32 / 1000.0).max(0.0);
            }

            total
        } else {
            let def = self.definitions.iter().find(|d| d.id == val.id);
            if def.is_some_and(has_scoping_condition) {
                let mut total = val.condition_active_secs;
                if let Some(start) = val.condition_active_start {
                    let elapsed = current_time.signed_duration_since(start);
                    total += (elapsed.num_milliseconds() as f32 / 1000.0).max(0.0);
                }
                total
            } else {
                val.activated_time
                    .or(val.first_event_time)
                    .map(|start| {
                        let elapsed = current_time.signed_duration_since(start);
                        (elapsed.num_milliseconds() as f32 / 1000.0).max(0.0)
                    })
                    .unwrap_or(0.0)
            }
        }
    }

    fn in_definition_order(&self) -> impl Iterator<Item = &ChallengeValue> {
        self.definitions.iter().filter_map(|def| self.values.get(&def.id))
    }

    /// Only challenges that have received at least one matching event
    pub fn snapshot_live(&self, current_time: chrono::NaiveDateTime) -> Vec<ChallengeValue> {
        self.in_definition_order()
            .filter(|val| val.first_event_time.is_some())
            .map(|val| {
                let duration_secs = self.calculate_duration(val, current_time);

                // EffectStacks: include pending (not-yet-flushed) stacks in the live value
                let pending_extra = self
                    .pending_stacks
                    .get(&val.id)
                    .map(|m| m.values().map(|&v| v as i64).sum::<i64>())
                    .unwrap_or(0);

                ChallengeValue {
                    id: val.id.clone(),
                    name: val.name.clone(),
                    value: val.value + pending_extra,
                    event_count: val.event_count,
                    by_player: val.by_player.clone(),
                    duration_secs,
                    first_event_time: val.first_event_time,
                    activated_time: val.activated_time,
                    condition_active_secs: val.condition_active_secs,
                    condition_active_start: val.condition_active_start,
                    enabled: val.enabled,
                    color: val.color,
                    columns: val.columns,
                    per_occurrence: val.per_occurrence,
                    occurrences: val.occurrences.clone(),
                }
            })
            .collect()
    }

    /// Finalized durations, for historical data
    pub fn snapshot(&self) -> Vec<ChallengeValue> {
        self.in_definition_order()
            .map(|val| {
                let duration_secs = self.finalized_duration(val);

                ChallengeValue {
                    id: val.id.clone(),
                    name: val.name.clone(),
                    value: val.value,
                    event_count: val.event_count,
                    by_player: val.by_player.clone(),
                    duration_secs,
                    first_event_time: val.first_event_time,
                    activated_time: val.activated_time,
                    condition_active_secs: val.condition_active_secs,
                    condition_active_start: val.condition_active_start,
                    enabled: val.enabled,
                    color: val.color,
                    columns: val.columns,
                    per_occurrence: val.per_occurrence,
                    occurrences: val.occurrences.clone(),
                }
            })
            .collect()
    }

    /// Phase-scoped: cumulative phase time; BossHpRange/Counter-scoped: condition-active time; unconditional: total
    /// encounter time.
    fn finalized_duration(&self, val: &ChallengeValue) -> f32 {
        let def = self.definitions.iter().find(|d| d.id == val.id);
        let phase_ids = def.and_then(|d| d.phase_ids());

        if let Some(phase_ids) = phase_ids {
            let total: f32 = phase_ids.iter().filter_map(|pid| self.phase_durations.get(pid)).sum();
            total.max(1.0)
        } else if val.condition_active_secs > 0.0 && def.is_some_and(has_scoping_condition) {
            val.condition_active_secs.max(1.0)
        } else {
            self.total_duration_secs.max(1.0)
        }
    }

    /// Called after each event to track when BossHpRange/Counter conditions are met.
    pub fn update_condition_tracking(&mut self, ctx: &ChallengeContext, timestamp: chrono::NaiveDateTime) {
        let can_open = self.finalized_at.is_none();
        for def in &self.definitions {
            if def.has_phase_condition() || !has_scoping_condition(def) {
                continue;
            }

            let conditions_met = def.conditions.iter().all(|c| match c {
                ChallengeCondition::BossHpRange { .. } | ChallengeCondition::Counter { .. } => {
                    c.matches(ctx, &self.entities, None, None, None, None)
                }
                _ => true,
            });

            let Some(val) = self.values.get_mut(&def.id) else {
                continue;
            };

            if conditions_met {
                if val.condition_active_start.is_none() && can_open {
                    val.condition_active_start = Some(timestamp);
                }
                if can_open {
                    val.open_occurrence(timestamp);
                }
            } else if let Some(start) = val.condition_active_start.take() {
                val.close_occurrence(timestamp);
                let elapsed = timestamp.signed_duration_since(start);
                val.condition_active_secs += (elapsed.num_milliseconds() as f32 / 1000.0).max(0.0);
            }
        }
    }

    pub fn definitions(&self) -> &[ChallengeDefinition] {
        &self.definitions
    }

    #[cfg(test)]
    pub fn get_value(&self, challenge_id: &str) -> Option<&ChallengeValue> {
        self.values.get(challenge_id)
    }

    pub(crate) fn boss_npc_ids(&self) -> Arc<[i64]> {
        Arc::clone(&self.boss_npc_ids)
    }

    pub(crate) fn process_damage(
        &mut self,
        ctx: &ChallengeContext,
        source: &EntityInfo,
        target: &EntityInfo,
        ability_id: u64,
        damage: i64,
        absorbed: i64,
        timestamp: chrono::NaiveDateTime,
    ) -> Vec<String> {
        if !self.active || (damage == 0 && absorbed == 0) {
            return Vec::new();
        }

        let mut updated = Vec::new();

        for def in &self.definitions {
            let (matches_metric, track_source, value) = match def.metric {
                ChallengeMetric::Damage => (true, true, damage),
                ChallengeMetric::DamageTaken => (true, false, damage),
                ChallengeMetric::DamageAbsorbed => (true, true, absorbed),
                _ => (false, false, 0),
            };

            if !matches_metric || value == 0 {
                continue;
            }

            if def.matches(ctx, &self.entities, Some(source), Some(target), Some(ability_id), None)
                && let Some(val) = self.values.get_mut(&def.id)
            {
                let entity = if track_source { source } else { target };
                // Players only, not companions/NPCs
                if entity.is_player {
                    if val.first_event_time.is_none() {
                        val.first_event_time = Some(timestamp);
                    }
                    val.credit(entity.entity_id, value, Some(timestamp), self.finalized_at.is_none());
                    updated.push(def.id.clone());
                }
            }
        }

        updated
    }

    pub(crate) fn process_healing(
        &mut self,
        ctx: &ChallengeContext,
        source: &EntityInfo,
        target: &EntityInfo,
        ability_id: u64,
        healing: i64,
        effective_healing: i64,
        timestamp: chrono::NaiveDateTime,
    ) -> Vec<String> {
        if !self.active || (healing == 0 && effective_healing == 0) {
            return Vec::new();
        }

        let mut updated = Vec::new();

        for def in &self.definitions {
            let (matches_metric, track_source, value) = match def.metric {
                ChallengeMetric::Healing => (true, true, healing),
                ChallengeMetric::EffectiveHealing => (true, true, effective_healing),
                ChallengeMetric::HealingTaken => (true, false, effective_healing),
                _ => (false, false, 0),
            };

            if !matches_metric || value == 0 {
                continue;
            }

            if def.matches(ctx, &self.entities, Some(source), Some(target), Some(ability_id), None)
                && let Some(val) = self.values.get_mut(&def.id)
            {
                let entity = if track_source { source } else { target };
                // Players only, not companions/NPCs
                if entity.is_player {
                    if val.first_event_time.is_none() {
                        val.first_event_time = Some(timestamp);
                    }
                    val.credit(entity.entity_id, value, Some(timestamp), self.finalized_at.is_none());
                    updated.push(def.id.clone());
                }
            }
        }

        updated
    }

    pub(crate) fn process_interrupt(
        &mut self,
        ctx: &ChallengeContext,
        source: &EntityInfo,
        ability_id: u64,
        timestamp: chrono::NaiveDateTime,
    ) -> Vec<String> {
        if !self.active {
            return Vec::new();
        }

        let mut updated = Vec::new();

        for def in &self.definitions {
            if def.metric != ChallengeMetric::InterruptCount {
                continue;
            }

            if def.matches(ctx, &self.entities, Some(source), None, Some(ability_id), None)
                && let Some(val) = self.values.get_mut(&def.id)
                && source.is_player
            {
                if val.first_event_time.is_none() {
                    val.first_event_time = Some(timestamp);
                }
                val.credit(source.entity_id, 1, Some(timestamp), self.finalized_at.is_none());
                updated.push(def.id.clone());
            }
        }

        updated
    }

    pub(crate) fn process_ability(
        &mut self,
        ctx: &ChallengeContext,
        source: &EntityInfo,
        target: &EntityInfo,
        ability_id: u64,
        timestamp: chrono::NaiveDateTime,
    ) -> Vec<String> {
        if !self.active {
            return Vec::new();
        }

        let mut updated = Vec::new();

        for def in &self.definitions {
            if def.metric != ChallengeMetric::AbilityCount {
                continue;
            }

            if def.matches(ctx, &self.entities, Some(source), Some(target), Some(ability_id), None)
                && let Some(val) = self.values.get_mut(&def.id)
            {
                // A challenge tracking by target (player) counts the target, else the source
                let entity = if target.is_player && has_player_target_condition(&def.conditions) {
                    target
                } else {
                    source
                };
                if entity.is_player {
                    if val.first_event_time.is_none() {
                        val.first_event_time = Some(timestamp);
                    }
                    val.credit(entity.entity_id, 1, Some(timestamp), self.finalized_at.is_none());
                    updated.push(def.id.clone());
                }
            }
        }

        updated
    }

    pub(crate) fn process_effect_applied(
        &mut self,
        ctx: &ChallengeContext,
        source: &EntityInfo,
        target: &EntityInfo,
        effect_id: u64,
        charges: i32,
        is_modify: bool,
        timestamp: chrono::NaiveDateTime,
    ) -> Vec<String> {
        if !self.active {
            return Vec::new();
        }

        let mut updated = Vec::new();

        for def in &self.definitions {
            if !matches!(def.metric, ChallengeMetric::EffectCount | ChallengeMetric::EffectStacks) {
                continue;
            }

            if def.matches(ctx, &self.entities, Some(source), Some(target), None, Some(effect_id)) {
                // A challenge tracking by target (player) counts the target, else the source
                let entity = if target.is_player && has_player_target_condition(&def.conditions) {
                    target
                } else {
                    source
                };
                if !entity.is_player {
                    continue;
                }

                match def.metric {
                    ChallengeMetric::EffectCount => {
                        if let Some(val) = self.values.get_mut(&def.id) {
                            if val.first_event_time.is_none() {
                                val.first_event_time = Some(timestamp);
                            }
                            val.credit(entity.entity_id, 1, Some(timestamp), self.finalized_at.is_none());
                            updated.push(def.id.clone());
                        }
                    }
                    ChallengeMetric::EffectStacks => {
                        let stacks = if is_modify { charges } else { charges.max(1) };
                        let pending = self.pending_stacks.entry(def.id.clone()).or_default();

                        if is_modify {
                            let current = pending.entry(entity.entity_id).or_insert(0);
                            *current = (*current).max(stacks);
                        } else {
                            // New application: flush any existing window first
                            if let Some(prev_max) = pending.remove(&entity.entity_id)
                                && let Some(val) = self.values.get_mut(&def.id)
                            {
                                val.credit(
                                    entity.entity_id,
                                    prev_max as i64,
                                    Some(timestamp),
                                    self.finalized_at.is_none(),
                                );
                            }
                            pending.insert(entity.entity_id, stacks);
                        }

                        if let Some(val) = self.values.get_mut(&def.id)
                            && val.first_event_time.is_none()
                        {
                            val.first_event_time = Some(timestamp);
                        }
                        updated.push(def.id.clone());
                    }
                    _ => {}
                }
            }
        }

        updated
    }

    pub(crate) fn process_effect_removed(
        &mut self,
        ctx: &ChallengeContext,
        source: &EntityInfo,
        target: &EntityInfo,
        effect_id: u64,
        timestamp: chrono::NaiveDateTime,
    ) -> Vec<String> {
        if !self.active {
            return Vec::new();
        }

        let mut updated = Vec::new();

        for def in &self.definitions {
            if def.metric != ChallengeMetric::EffectStacks {
                continue;
            }

            if def.matches(ctx, &self.entities, Some(source), Some(target), None, Some(effect_id)) {
                let entity = if target.is_player && has_player_target_condition(&def.conditions) {
                    target
                } else {
                    source
                };
                if !entity.is_player {
                    continue;
                }

                if let Some(pending) = self.pending_stacks.get_mut(&def.id)
                    && let Some(max_stacks) = pending.remove(&entity.entity_id)
                    && let Some(val) = self.values.get_mut(&def.id)
                {
                    val.credit(
                        entity.entity_id,
                        max_stacks as i64,
                        Some(timestamp),
                        self.finalized_at.is_none(),
                    );
                    if val.first_event_time.is_none() {
                        val.first_event_time = Some(timestamp);
                    }
                    updated.push(def.id.clone());
                }
            }
        }

        updated
    }

    fn flush_all_pending_stacks(&mut self) {
        for (challenge_id, entity_map) in self.pending_stacks.drain() {
            if let Some(val) = self.values.get_mut(&challenge_id) {
                for (entity_id, max_stacks) in entity_map {
                    val.credit(entity_id, max_stacks as i64, None, false);
                }
            }
        }
    }
}

fn secs_between(start: chrono::NaiveDateTime, end: chrono::NaiveDateTime) -> f32 {
    (end.signed_duration_since(start).num_milliseconds() as f32 / 1000.0).max(0.0)
}

fn has_scoping_condition(def: &ChallengeDefinition) -> bool {
    def.conditions.iter().any(|c| {
        matches!(
            c,
            ChallengeCondition::BossHpRange { .. } | ChallengeCondition::Counter { .. }
        )
    })
}

/// Whether count metrics track by target (received) instead of source (used).
fn has_player_target_condition(conditions: &[ChallengeCondition]) -> bool {
    conditions.iter().any(|c| {
        matches!(c,
            ChallengeCondition::Target { matcher }
                if matches!(matcher,
                    EntityFilter::AnyPlayer
                    | EntityFilter::LocalPlayer
                    | EntityFilter::OtherPlayers
                    | EntityFilter::AnyPlayerOrCompanion
                )
        )
    })
}
