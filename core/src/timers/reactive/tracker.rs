//! Feeds a boss's logged casts and effects into its model and answers when a timer's ability comes
//! next. State lives only inside one combat: a new combat start drops every instance.

use chrono::{Duration, NaiveDateTime};
use hashbrown::{HashMap, HashSet};

use super::data::AreaModels;
use super::npc::{Board, NpcModel};
use crate::game_data::Difficulty;
use crate::signal_processor::GameSignal;

/// What the model says about the next cast of a timer's ability
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Forecast {
    /// No live NPC with a model for it, or the prediction is contested: keep the static duration
    Unknown,
    /// The NPC cannot cast it now (wrong stage, locked)
    NotPossible,
    At(NaiveDateTime),
    /// A near tie with a higher-priority rival: an opted-in bar moves later to it, never earlier
    Tied(NaiveDateTime),
    /// The slot is shared with this many equal-priority rivals: a random pick decides who takes it
    Shared(NaiveDateTime, u8),
}

pub(crate) struct ReactiveTracker {
    models: AreaModels,
    /// Live NPC entity → its model
    instances: HashMap<i64, NpcModel>,
    hp: HashMap<i64, f64>,
    combat_start: Option<NaiveDateTime>,
    /// Ability cast by a tracked NPC in the signal last observed
    just_cast: Option<i64>,
    /// NPC deaths this combat (class id, secs): an NPC seen later may start its clocks from them
    deaths: Vec<(i64, f64)>,
    /// Tracked NPC entity → who it targets now, and who it targeted at its last cast or turned to since
    /// (a shot aimed off the current target shows as a target switch into its channel)
    targets: HashMap<i64, i64>,
    cast_targets: HashMap<i64, Vec<i64>>,
    /// Picks each model's tuned cooldowns (`cd_tiers`) as its NPC first shows up
    difficulty: Option<Difficulty>,
}

impl ReactiveTracker {
    /// Keeps the models of NPCs that own a wanted ability, or sit on the priority board when it is open.
    /// None when there is nothing to track.
    pub fn new(mut models: AreaModels, wanted: HashSet<i64>, board: bool) -> Option<Self> {
        models.retain(|_, npc| (board && npc.board) || npc.abilities.iter().any(|a| wanted.contains(&a.id)));
        (!models.is_empty()).then(|| Self {
            models,
            instances: HashMap::new(),
            hp: HashMap::new(),
            combat_start: None,
            just_cast: None,
            deaths: Vec::new(),
            targets: HashMap::new(),
            cast_targets: HashMap::new(),
            difficulty: None,
        })
    }

    pub fn set_difficulty(&mut self, difficulty: Option<Difficulty>) {
        self.difficulty = difficulty;
    }

    /// The model knows this NPC (some difficulty's id can be missing from it)
    pub(crate) fn tracks(&self, npc_id: i64) -> bool {
        self.models.contains_key(&npc_id)
    }

    pub(crate) fn reset(&mut self) {
        self.instances.clear();
        self.hp.clear();
        self.combat_start = None;
        self.just_cast = None;
        self.deaths.clear();
        self.targets.clear();
        self.cast_targets.clear();
    }

    /// The NPC's model, started at `start` (its first line in the combat) when new
    fn instance(&mut self, entity: i64, npc: i64, master: bool, start: f64) -> Option<&mut NpcModel> {
        let data = self.models.get(&npc)?;
        let difficulty = self.difficulty;
        let deaths = &self.deaths;
        Some(self.instances.entry(entity).or_insert_with(|| {
            let mut model = NpcModel::new(data.for_difficulty(difficulty), master);
            model.start(start.max(0.0));
            // the NPCs whose deaths start its combat may have died before it showed up
            for &(npc, t) in deaths {
                model.on_starter_death(t, npc);
            }
            model
        }))
    }

    /// Feed one signal. `combat_start` is None outside combat: nothing is tracked then.
    /// Returns true when a tracked NPC's state changed.
    pub fn observe(&mut self, signal: &GameSignal, combat_start: Option<NaiveDateTime>, master: bool) -> bool {
        self.just_cast = None;
        if combat_start != self.combat_start {
            self.reset();
            self.combat_start = combat_start;
        }
        let Some(start) = combat_start else { return false };
        let secs = |ts: &NaiveDateTime| ts.signed_duration_since(start).num_milliseconds() as f64 / 1000.0;
        match signal {
            GameSignal::AbilityActivated {
                ability_id,
                source_id,
                source_npc_id,
                timestamp,
                ..
            } => {
                let hp = self.hp.get(source_id).copied().unwrap_or(100.0);
                let Some(model) = self.instance(*source_id, *source_npc_id, master, 0.0) else {
                    return false;
                };
                model.on_cast(secs(timestamp), *ability_id, hp);
                self.just_cast = Some(*ability_id);
                let cast_targets = self.cast_targets.entry(*source_id).or_default();
                cast_targets.clear();
                cast_targets.extend(self.targets.get(source_id));
                true
            }
            GameSignal::TargetChanged {
                source_id,
                source_npc_id,
                target_id,
                ..
            } => {
                if self.models.contains_key(source_npc_id) {
                    self.targets.insert(*source_id, *target_id);
                    if let Some(cast_targets) = self.cast_targets.get_mut(source_id)
                        && !cast_targets.contains(target_id)
                    {
                        cast_targets.push(*target_id);
                    }
                }
                false
            }
            GameSignal::TargetCleared { source_id, .. } => {
                self.targets.remove(source_id);
                false
            }
            GameSignal::AbilityFailed {
                ability_id,
                source_id,
                source_npc_id,
                timestamp,
            } => self
                .instance(*source_id, *source_npc_id, master, 0.0)
                .is_some_and(|model| model.on_failed(secs(timestamp), *ability_id)),
            GameSignal::EffectApplied {
                effect_id,
                target_id,
                target_npc_id,
                timestamp,
                ..
            } => self.effect(*target_id, *target_npc_id, master, secs(timestamp), true, *effect_id),
            GameSignal::EffectRemoved {
                effect_id,
                target_id,
                target_npc_id,
                timestamp,
                ..
            } => self.effect(*target_id, *target_npc_id, master, secs(timestamp), false, *effect_id),
            // an NPC that joins later (Ruugar after the bridge crew) starts its clocks when it shows up
            GameSignal::NpcFirstSeen {
                entity_id,
                npc_id,
                timestamp,
                ..
            } => {
                let fresh = !self.instances.contains_key(entity_id);
                self.instance(*entity_id, *npc_id, master, secs(timestamp)).is_some() && fresh
            }
            GameSignal::BossHpChanged {
                entity_id,
                npc_id,
                new_hp_percent,
                ..
            } => {
                if self.models.contains_key(npc_id) {
                    self.hp.insert(*entity_id, f64::from(*new_hp_percent));
                }
                false
            }
            GameSignal::EntityDeath {
                entity_id,
                npc_id,
                timestamp,
                ..
            } => {
                let t = secs(timestamp);
                if *npc_id != 0 {
                    self.deaths.push((*npc_id, t));
                }
                if self.instances.remove(entity_id).is_some() {
                    self.targets.remove(entity_id);
                    self.cast_targets.remove(entity_id);
                    return true;
                }
                // the target of a channel died: the channel fails where its cooldown hangs on the target
                let mut failed = false;
                for (entity, model) in &mut self.instances {
                    if self
                        .cast_targets
                        .get(entity)
                        .is_some_and(|targets| targets.contains(entity_id))
                    {
                        failed |= model.on_target_death(t);
                    }
                }
                if failed {
                    return true;
                }
                // an add's death can fire a rule on a tracked NPC
                for (entity, model) in &mut self.instances {
                    model.on_npc_death(t, *npc_id, self.hp.get(entity).copied().unwrap_or(100.0));
                }
                *npc_id != 0 && !self.instances.is_empty()
            }
            _ => false,
        }
    }

    fn effect(&mut self, entity: i64, npc: i64, master: bool, t: f64, applied: bool, effect_id: i64) -> bool {
        let hp = self.hp.get(&entity).copied().unwrap_or(100.0);
        let fresh = !self.instances.contains_key(&entity);
        let Some(model) = self.instance(entity, npc, master, 0.0) else {
            return false;
        };
        // players' effects on the boss never move the model: no change unless it used the effect
        model.on_effect(t, applied, effect_id, hp) || fresh
    }

    /// One of `abilities` was cast by a tracked NPC in the signal last observed
    pub(crate) fn was_just_cast(&self, abilities: &[u64]) -> bool {
        self.just_cast
            .is_some_and(|cast| abilities.iter().any(|&a| a as i64 == cast))
    }

    #[cfg(test)]
    pub(super) fn instance_count(&self) -> usize {
        self.instances.len()
    }

    /// The priority board of the first live NPC with one (its times in seconds since combat start)
    pub(crate) fn board(&mut self, now: NaiveDateTime) -> Option<(NaiveDateTime, Board)> {
        let start = self.combat_start?;
        let t = now.signed_duration_since(start).num_milliseconds() as f64 / 1000.0;
        let mut entities: Vec<i64> = self.instances.keys().copied().collect();
        entities.sort_unstable();
        entities.into_iter().find_map(|entity| {
            let hp = self.hp.get(&entity).copied().unwrap_or(100.0);
            let model = self.instances.get_mut(&entity).filter(|m| m.on_board())?;
            let board = model.board(t, hp);
            (!board.rows.is_empty()).then_some((start, board))
        })
    }

    /// The earliest uncontested prediction for any of `abilities` over the live NPCs
    pub(crate) fn forecast(&mut self, abilities: &[u64], now: NaiveDateTime) -> Forecast {
        let Some(start) = self.combat_start else {
            return Forecast::Unknown;
        };
        let t = now.signed_duration_since(start).num_milliseconds() as f64 / 1000.0;
        let (mut earliest, mut modelled, mut open) = (None::<(f64, bool, u8)>, false, false);
        for (entity, model) in &mut self.instances {
            let hp = self.hp.get(entity).copied().unwrap_or(100.0);
            for prediction in abilities.iter().filter_map(|&a| model.predict(a as i64, t, hp)) {
                modelled = true;
                match prediction.time {
                    Some(time) if !prediction.contested => {
                        if earliest.is_none_or(|(e, ..)| time < e) {
                            earliest = Some((time, prediction.tied, prediction.rivals));
                        }
                    }
                    Some(_) => open = true,
                    None => {}
                }
            }
        }
        match earliest {
            Some((time, tied, rivals)) => {
                let at = start + Duration::milliseconds((time * 1000.0).round() as i64);
                match (tied, rivals) {
                    (true, _) => Forecast::Tied(at),
                    (false, 0) => Forecast::At(at),
                    (false, n) => Forecast::Shared(at, n),
                }
            }
            None if modelled && !open => Forecast::NotPossible,
            None => Forecast::Unknown,
        }
    }
}

impl std::fmt::Debug for ReactiveTracker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReactiveTracker")
            .field("models", &self.models.len())
            .field("instances", &self.instances.len())
            .finish()
    }
}
