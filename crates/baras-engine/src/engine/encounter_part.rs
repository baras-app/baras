use std::sync::Arc;

use chrono::{NaiveDateTime, TimeDelta};

use super::{AreaLoader, Encounters, Settings, TimerScope};
use crate::dsl::{AreaDefinitions, BossEncounterDefinition, LoadedBoss, Trigger, seconds};
use crate::encounter::EncounterState;
use crate::encounter::lifecycle::Lifecycle;
use crate::session::SessionCache;
use crate::timers::TimerManager;

pub(super) struct EncounterPart {
    pub timers: TimerManager,
    loader: Arc<AreaLoader>,
    scope: TimerScope,
    /// The last one asked for, also when it had no definitions: the ones before it then stay loaded
    installed_area: i64,
    found: bool,
    /// The last one that had definitions
    loaded_area: i64,
    /// The loaded definitions have conditions on a timer's time left
    reads_timers: bool,
    /// Seconds into the fight that phases and timers wait for, in order
    combat_times: Vec<f32>,
}

impl EncounterPart {
    pub fn new(encounters: Encounters, settings: &Settings) -> Self {
        let mut timers = TimerManager::new();
        if encounters.scope == TimerScope::ForPhases {
            timers = timers.without_spoken_numbers();
        }
        let mut part = Self {
            timers,
            loader: encounters.files.into_loader(),
            scope: encounters.scope,
            installed_area: 0,
            found: false,
            loaded_area: 0,
            reads_timers: false,
            combat_times: Vec::new(),
        };
        part.set_timers_up(settings);
        part
    }

    fn set_timers_up(&mut self, settings: &Settings) {
        self.timers.set_preferences(settings.timers.clone());
        self.timers.set_display(settings.timer_display.clone());
        self.timers
            .set_board_enabled(settings.boss_board && self.scope == TimerScope::All);
    }

    pub fn apply(&mut self, old: &Settings, new: &Settings, cache: &mut SessionCache) {
        self.set_timers_up(new);
        // The board's models are read with the definitions, and these have the switched off phases and counters
        let board_on = new.boss_board && !old.boss_board && self.scope == TimerScope::All;
        if board_on || new.timers.phases != old.timers.phases || new.timers.counters != old.timers.counters {
            self.reload(cache);
        }
    }

    pub fn with_bosses(timers: TimerManager, bosses: Vec<LoadedBoss>, cache: &mut SessionCache) -> Self {
        let mut part = Self {
            timers,
            loader: Arc::new(|_: i64| None),
            scope: TimerScope::All,
            installed_area: 0,
            found: false,
            loaded_area: 0,
            reads_timers: false,
            combat_times: Vec::new(),
        };
        part.install(0, bosses.into(), false, cache);
        part
    }

    pub fn has_definitions(&self) -> bool {
        self.found
    }

    pub fn is_loaded(&self, area_id: i64) -> bool {
        self.found && self.installed_area == area_id
    }

    pub fn loaded_area(&self) -> i64 {
        self.loaded_area
    }

    pub fn definitions(&self, area_id: i64) -> Option<AreaDefinitions> {
        let mut definitions = (self.loader)(area_id)?;
        self.timers.preferences().apply_switches(&mut definitions.bosses);
        Some(definitions)
    }

    pub fn enter_area(&mut self, area_id: i64, cache: &mut SessionCache) {
        if area_id != 0 && area_id != self.installed_area {
            self.load(area_id, false, cache);
        }
    }

    /// Returns what it was given if that has another scope, which a running part cannot change
    pub fn replace(&mut self, encounters: Encounters) -> Option<Encounters> {
        if encounters.scope != self.scope {
            return Some(encounters);
        }
        self.loader = encounters.files.into_loader();
        None
    }

    pub fn reload(&mut self, cache: &mut SessionCache) {
        self.installed_area = 0;
        let area_id = cache.current_area.area_id;
        if area_id != 0 {
            self.load(area_id, true, cache);
        }
    }

    /// `edited`: for the fight going on too
    fn load(&mut self, area_id: i64, edited: bool, cache: &mut SessionCache) {
        self.installed_area = area_id;
        let loaded = self.definitions(area_id);
        self.found = loaded.is_some();
        if let Some(definitions) = loaded {
            self.loaded_area = area_id;
            self.install(area_id, definitions, edited, cache);
        }
    }

    fn install(&mut self, area_id: i64, definitions: AreaDefinitions, edited: bool, cache: &mut SessionCache) {
        let bosses = &definitions.bosses;
        self.reads_timers = bosses.iter().any(|boss| reads_timers(boss));
        self.combat_times = combat_times(bosses);
        let bosses = match self.scope {
            TimerScope::All => bosses.clone(),
            TimerScope::ForPhases => bosses.iter().map(with_phase_timers_only).collect(),
        };
        if edited {
            self.timers.invalidate_definitions_cache();
        }
        self.timers.load_boss_definitions(bosses);
        cache.install_area_definitions(area_id, definitions, edited);
    }

    pub fn next_combat_time(&self, lifecycle: &Lifecycle) -> Option<NaiveDateTime> {
        if self.combat_times.is_empty() || lifecycle.state != EncounterState::InCombat {
            return None;
        }
        let passed = self
            .combat_times
            .partition_point(|secs| *secs <= lifecycle.combat_time_secs);
        let secs = *self.combat_times.get(passed)?;
        let mut ms = (secs * 1000.0).round() as i64;
        // Combat time counts whole milliseconds and has to reach `secs`
        if (ms as f32 / 1000.0) < secs {
            ms += 1;
        }
        lifecycle
            .enter_combat_time?
            .checked_add_signed(TimeDelta::try_milliseconds(ms)?)
    }

    pub fn update_timer_snapshot(&self, cache: &mut SessionCache, at: NaiveDateTime) {
        if self.reads_timers {
            let snapshot = self.timers.timer_remaining_snapshot_at(at);
            cache.current_encounter_mut().mechanics.update_timer_snapshot(snapshot);
        }
    }

    pub fn end_step(&mut self) {
        if self.scope == TimerScope::ForPhases {
            self.timers.take_cues();
        }
    }
}

fn reads_timers(boss: &BossEncounterDefinition) -> bool {
    let markers = boss.entities.iter().flat_map(|entity| &entity.hp_markers);
    boss.needs_timer_snapshot()
        || markers
            .flat_map(|marker| &marker.conditions)
            .any(|condition| condition.uses_timer_time_remaining())
}

fn combat_times(bosses: &[LoadedBoss]) -> Vec<f32> {
    fn collect(trigger: &Trigger, times: &mut Vec<f32>) {
        match trigger {
            // One that never comes would hide every later one
            Trigger::TimeElapsed { secs } if secs.is_finite() => times.push(seconds::bounded(*secs)),
            Trigger::AnyOf { conditions } => conditions.iter().for_each(|branch| collect(branch, times)),
            _ => {}
        }
    }

    let mut times = Vec::new();
    for boss in bosses {
        for phase in &boss.phases {
            collect(&phase.start_trigger, &mut times);
        }
        for timer in &boss.timers {
            collect(&timer.trigger, &mut times);
            timer
                .cancel_trigger
                .iter()
                .for_each(|trigger| collect(trigger, &mut times));
        }
    }
    times.sort_by(f32::total_cmp);
    times.dedup();
    times
}

fn with_phase_timers_only(boss: &LoadedBoss) -> LoadedBoss {
    let relevant = boss.phase_relevant_timer_ids();
    let mut boss = boss.clone();
    boss.def.timers.retain(|timer| relevant.contains(&timer.id));
    boss
}
