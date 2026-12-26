use std::collections::{HashMap, HashSet};

use baras_types::{Discipline, TimerDisplay};

use super::Engine;
use crate::timers::TimerPreferences;

/// The ids of the picked talents
pub type Talents = HashMap<Discipline, HashSet<String>>;

/// What a player can change while a log runs
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    /// From gear, for the effects it shortens
    pub alacrity_percent: f32,
    /// Added to durations that alacrity shortens. May be negative
    pub latency_ms: i16,
    /// For the effects that depend on them
    pub talents: Talents,
    pub timers: TimerPreferences,
    pub timer_display: TimerDisplay,
    /// Also run the models the Boss Priority board shows
    pub boss_board: bool,
}

impl Engine {
    pub fn with_settings(mut self, settings: Settings) -> Self {
        self.set_settings(settings);
        self
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Applies what differs. Bars and effects that run stay as they started. Turning the boss board on, or a phase or
    /// counter on or off, loads the current area again, see `set_encounters`.
    pub fn set_settings(&mut self, settings: Settings) {
        if settings == self.settings {
            return;
        }
        let old = std::mem::replace(&mut self.settings, settings);
        if let Some(effects) = &mut self.effects {
            effects.set_alacrity(self.settings.alacrity_percent);
            effects.set_latency(self.settings.latency_ms);
            effects.set_talents(self.settings.talents.clone());
        }
        if let Some(part) = &mut self.encounters {
            part.apply(&old, &self.settings, &mut self.cache);
        }
    }
}
