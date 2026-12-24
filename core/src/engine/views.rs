use baras_types::TimerDisplay;

use super::Engine;
use crate::context::GameTime;
use crate::dsl::{AreaDefinitions, LoadedBoss};
use crate::effects::{DisplayTarget, EffectDefinition, EffectTracker};
use crate::encounter::summary::EncounterHistory;
use crate::timers::{BossBoard, TimerPreferences};

/// For a UI that also shows what is not running, and what its settings work on
impl Engine {
    /// Stands still while nothing is logged, unlike `now`
    pub fn last_line_at(&self) -> Option<GameTime> {
        self.clock.known().map(GameTime::from_log)
    }

    /// Made `with_effects`
    pub fn tracks_effects(&self) -> bool {
        self.effects.is_some()
    }

    /// Also true for effects that `effects` leaves out: past their duration estimate, but not ended in the log
    pub fn has_active_effects(&self) -> bool {
        self.effects.as_ref().is_some_and(EffectTracker::has_active_effects)
    }

    /// For a check that has to see every change, also of effects that are not shown
    #[doc(hidden)]
    pub fn effect_tracker(&self) -> Option<&EffectTracker> {
        self.effects.as_ref()
    }

    /// Effects to show on `target` even while they are off, each with the icon it had last
    pub fn uptime_effects(&self, target: DisplayTarget) -> Vec<(&EffectDefinition, u64)> {
        let Some(effects) = &self.effects else {
            return Vec::new();
        };
        effects
            .uptime_definitions(target)
            .into_iter()
            .map(|def| (def, effects.uptime_placeholder_icon(def)))
            .collect()
    }

    /// The player logged out: nothing is shown as missing until the next one is known
    pub fn clear_uptime_tracking(&mut self) {
        if let Some(effects) = &mut self.effects {
            effects.clear_uptime_tracking();
        }
    }

    /// `None` while it is off or nothing is modeled
    pub fn boss_board(&self) -> Option<&BossBoard> {
        self.encounters.as_ref()?.timers.boss_board()
    }

    /// `None` unless they are the ones loaded now
    pub fn area_bosses(&self, area_id: i64) -> Option<&[LoadedBoss]> {
        let loaded = self.encounters.as_ref()?.is_loaded(area_id);
        loaded.then(|| self.cache.boss_definitions())
    }

    /// Any area's, read anew
    pub fn load_area_definitions(&self, area_id: i64) -> Option<AreaDefinitions> {
        self.encounters.as_ref()?.definitions(area_id)
    }

    /// Copies, for a timer replay
    pub fn timer_settings(&self) -> Option<(TimerPreferences, TimerDisplay)> {
        let timers = &self.encounters.as_ref()?.timers;
        Some((timers.preferences().clone(), timers.display().clone()))
    }

    /// The log may still show that the player is where the log before it ended
    pub fn area_resume_pending(&self) -> bool {
        self.resume.is_some()
    }

    #[doc(hidden)]
    pub fn fight_history_mut(&mut self) -> &mut EncounterHistory {
        &mut self.cache.encounter_history
    }
}
