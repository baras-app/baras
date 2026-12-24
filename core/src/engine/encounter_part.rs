use std::sync::Arc;

use chrono::NaiveDateTime;

use super::{AreaLoader, Encounters, TimerScope};
use crate::dsl::{AreaDefinitions, BossEncounterDefinition, LoadedBoss};
use crate::state::SessionCache;
use crate::timers::TimerManager;

pub(super) struct EncounterPart {
    pub timers: TimerManager,
    loader: Arc<AreaLoader>,
    scope: TimerScope,
    /// The last one asked for, also when it had no definitions: the ones before it then stay loaded
    installed_area: i64,
    found: bool,
    /// The loaded definitions have conditions on a timer's time left
    reads_timers: bool,
}

impl EncounterPart {
    pub fn new(encounters: Encounters) -> Self {
        let mut timers = TimerManager::new();
        if encounters.scope == TimerScope::ForPhases {
            timers = timers.without_spoken_numbers();
        }
        timers.set_preferences(encounters.preferences);
        timers.set_display(encounters.display);
        timers.set_board_enabled(encounters.board && encounters.scope == TimerScope::All);
        Self {
            timers,
            loader: encounters.files.into_loader(),
            scope: encounters.scope,
            installed_area: 0,
            found: false,
            reads_timers: false,
        }
    }

    pub fn with_bosses(timers: TimerManager, bosses: Vec<LoadedBoss>, cache: &mut SessionCache) -> Self {
        let mut part = Self {
            timers,
            loader: Arc::new(|_: i64| None),
            scope: TimerScope::All,
            installed_area: 0,
            found: false,
            reads_timers: false,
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

    pub fn definitions(&self, area_id: i64) -> Option<AreaDefinitions> {
        (self.loader)(area_id)
    }

    pub fn enter_area(&mut self, area_id: i64, cache: &mut SessionCache) {
        if area_id != 0 && area_id != self.installed_area {
            self.load(area_id, false, cache);
        }
    }

    pub fn reload(&mut self, loader: Option<Arc<AreaLoader>>, cache: &mut SessionCache) {
        if let Some(loader) = loader {
            self.loader = loader;
        }
        self.installed_area = 0;
        let area_id = cache.current_area.area_id;
        if area_id != 0 {
            self.load(area_id, true, cache);
        }
    }

    /// `edited`: for the fight going on too
    fn load(&mut self, area_id: i64, edited: bool, cache: &mut SessionCache) {
        self.installed_area = area_id;
        let loaded = (self.loader)(area_id);
        self.found = loaded.is_some();
        if let Some(mut definitions) = loaded {
            self.timers.preferences().apply_switches(&mut definitions.bosses);
            self.install(area_id, definitions, edited, cache);
        }
    }

    fn install(&mut self, area_id: i64, definitions: AreaDefinitions, edited: bool, cache: &mut SessionCache) {
        let bosses = &definitions.bosses;
        self.reads_timers = bosses.iter().any(|boss| reads_timers(boss));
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

fn with_phase_timers_only(boss: &LoadedBoss) -> LoadedBoss {
    let relevant = boss.phase_relevant_timer_ids();
    let mut boss = boss.clone();
    boss.def.timers.retain(|timer| relevant.contains(&timer.id));
    boss
}
