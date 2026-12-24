//! The session of the open log. Until the app reads logs through `Engine` it is a `ParsingSession`, with the
//! engine's own names for everything the app asks of it.

use std::path::Path;
use std::sync::Arc;

use baras_core::context::{GameTime, ParsingSession};
use baras_core::effects::tracker::EffectView;
use baras_core::engine::AreaLoader;
use baras_core::timers::{BossBoard, TimerBar, TimerPreferences};
use baras_core::{
    DefinitionSet, DisplayTarget, EffectDefinition, EffectTracker, EncounterHistory, EncounterSummary, NewTargetInfo,
    SessionCache, TimerManager,
};
use baras_types::TimerDisplay;
use chrono::NaiveDateTime;

use crate::state::MutexExt;

pub type LiveSession = ParsingSession;

pub trait LiveView {
    fn path(&self) -> &Path;
    /// From the file name
    fn started(&self) -> Option<NaiveDateTime>;

    fn cache(&self) -> &SessionCache;
    fn finished_fight(&self, encounter_id: u64) -> Option<&EncounterSummary>;
    fn fight_history_mut(&mut self) -> &mut EncounterHistory;
    fn now(&self) -> Option<GameTime>;
    /// Stands still while nothing is logged, unlike `now`
    fn last_line_at(&self) -> Option<GameTime>;
    fn timer_settings(&self) -> Option<(TimerPreferences, TimerDisplay)>;
    /// For drawing. `show` must not lock the session again
    fn views<R>(&self, show: impl FnOnce(&Views) -> R) -> R;
    /// Players the local player put an effect on, since the last call
    fn take_new_targets(&self) -> Vec<NewTargetInfo>;

    fn set_loader(&mut self, loader: Arc<AreaLoader>);
    /// Loads the current area again. The fight keeps its phase, counters and HP; all boss timers are replaced
    fn reload_encounters(&mut self, loader: Option<Arc<AreaLoader>>);
    fn set_effect_definitions(&mut self, definitions: DefinitionSet);
    fn set_timer_preferences(&mut self, preferences: TimerPreferences);
    fn set_alacrity(&mut self, percent: f32);
    fn set_latency(&mut self, ms: i16);
    fn clear_uptime_tracking(&mut self);
}

impl LiveView for ParsingSession {
    fn path(&self) -> &Path {
        self.active_file.as_deref().unwrap_or(Path::new(""))
    }

    fn started(&self) -> Option<NaiveDateTime> {
        self.game_session_date
    }

    fn cache(&self) -> &SessionCache {
        self.session_cache.as_ref().expect("made with one")
    }

    fn finished_fight(&self, encounter_id: u64) -> Option<&EncounterSummary> {
        let fights = self.cache().encounter_history.summaries();
        fights.iter().rfind(|fight| fight.encounter_id == encounter_id)
    }

    fn fight_history_mut(&mut self) -> &mut EncounterHistory {
        &mut self.session_cache.as_mut().expect("made with one").encounter_history
    }

    fn now(&self) -> Option<GameTime> {
        self.interpolated_game_time()
            .or(self.last_event_time)
            .map(GameTime::from_log)
    }

    fn last_line_at(&self) -> Option<GameTime> {
        self.last_event_time.map(GameTime::from_log)
    }

    fn timer_settings(&self) -> Option<(TimerPreferences, TimerDisplay)> {
        let timers = self.timer_manager()?;
        let timers = timers.locked();
        Some((timers.preferences().clone(), timers.display().clone()))
    }

    fn views<R>(&self, show: impl FnOnce(&Views) -> R) -> R {
        let (effects, timers) = (self.effect_tracker(), self.timer_manager());
        let mut effects = effects.as_ref().map(|effects| effects.locked());
        if let Some(effects) = &mut effects {
            effects.remember_uptime_icons();
        }
        let timers = timers.as_ref().map(|timers| timers.locked());
        show(&Views {
            cache: self.cache(),
            effects: effects.as_deref(),
            effects_now: self.effects_now(),
            timers: timers.as_deref(),
            timers_now: self.timers_now(),
        })
    }

    fn take_new_targets(&self) -> Vec<NewTargetInfo> {
        self.effect_tracker()
            .map(|effects| effects.locked().take_new_targets())
            .unwrap_or_default()
    }

    fn set_loader(&mut self, loader: Arc<AreaLoader>) {
        self.set_definition_loader(Arc::new(Box::new(move |area_id| loader(area_id))));
    }

    fn reload_encounters(&mut self, loader: Option<Arc<AreaLoader>>) {
        if let Some(loader) = loader {
            self.set_loader(loader);
        }
        let area_id = self.cache().current_area.area_id;
        if area_id == 0 {
            return;
        }
        let Some(definitions) = self.load_area_definitions(area_id) else {
            return;
        };
        // Or timers that did not change would not load again
        if let Some(timers) = self.timer_manager() {
            timers.locked().invalidate_definitions_cache();
        }
        self.install_area_definitions(area_id, definitions, true);
    }

    fn set_effect_definitions(&mut self, definitions: DefinitionSet) {
        self.set_definitions(definitions);
    }

    fn set_timer_preferences(&mut self, preferences: TimerPreferences) {
        if let Some(timers) = self.timer_manager() {
            timers.locked().set_preferences(preferences);
        }
    }

    fn set_alacrity(&mut self, percent: f32) {
        self.set_effect_alacrity(percent);
    }

    fn set_latency(&mut self, ms: i16) {
        self.set_effect_latency(ms);
    }

    fn clear_uptime_tracking(&mut self) {
        if let Some(effects) = self.effect_tracker() {
            effects.locked().clear_uptime_tracking();
        }
    }
}

/// The part of `Engine` that overlays draw
pub struct Views<'a> {
    cache: &'a SessionCache,
    effects: Option<&'a EffectTracker>,
    /// Ahead of the timers' clock by the age of a log opened late
    effects_now: Option<GameTime>,
    timers: Option<&'a TimerManager>,
    timers_now: Option<GameTime>,
}

impl Views<'_> {
    pub fn cache(&self) -> &SessionCache {
        self.cache
    }

    pub fn effects_now(&self) -> Option<GameTime> {
        self.effects_now
    }

    pub fn timers_now(&self) -> Option<GameTime> {
        self.timers_now
    }

    /// False for a finished log
    pub fn tracks_effects(&self) -> bool {
        self.effects.is_some()
    }

    pub fn has_active_effects(&self) -> bool {
        self.effects.is_some_and(EffectTracker::has_active_effects)
    }

    pub fn effects_on(&self, target: DisplayTarget) -> impl Iterator<Item = EffectView<'_>> {
        self.effects
            .zip(self.effects_now)
            .into_iter()
            .flat_map(move |(effects, now)| effects.views_on(target, now))
    }

    /// Effects to show even while they are off, each with the icon it had last
    pub fn uptime_effects(&self, target: DisplayTarget) -> Vec<(&EffectDefinition, u64)> {
        let Some(effects) = self.effects else {
            return Vec::new();
        };
        effects
            .uptime_definitions(target)
            .into_iter()
            .map(|def| (def, effects.uptime_placeholder_icon(def)))
            .collect()
    }

    pub fn boss_timers(&self) -> Vec<TimerBar> {
        self.timers
            .zip(self.timers_now)
            .map(|(timers, now)| timers.bars(now))
            .unwrap_or_default()
    }

    pub fn boss_board(&self) -> Option<&BossBoard> {
        self.timers?.boss_board()
    }
}
