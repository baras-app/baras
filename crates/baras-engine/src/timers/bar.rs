//! A timer as the player sees it: all a UI needs to draw one

use chrono::NaiveDateTime;

use super::{ActiveTimer, TimerDisplayTarget, TimerManager};
use crate::game_time::GameTime;
use crate::intern::resolve;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarState {
    Running,
    /// At zero, waiting for its cast ("~0")
    Held,
    /// Shows an X and stands still
    Canceled {
        at: GameTime,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarForecast {
    /// Before the zero: when the cast is likely
    pub window_secs: f32,
    /// Bars with the same number wait for one boss turn, which only one of them gets
    pub shared_turn: Option<u8>,
    /// By the boss model; else the window is an authored one
    pub predicted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimerBar {
    /// Definition id
    pub id: String,
    /// Log id of the caster or target the timer runs per
    pub instance: Option<i64>,
    pub name: String,
    pub source_name: Option<&'static str>,
    pub target_name: Option<&'static str>,
    pub color: [u8; 4],
    pub icon_ability_id: Option<u64>,
    pub started_at: GameTime,
    /// The zero on screen
    pub ends_at: GameTime,
    pub state: BarState,
    /// Empty = alerts only: not a bar at all
    pub display_targets: Vec<TimerDisplayTarget>,
    /// 0 = from the start
    pub show_at_secs: f32,
    /// The player set the lead-in on this timer: overlay-wide lead-in settings leave it alone
    pub show_at_from_pref: bool,
    pub forecast: Option<BarForecast>,
}

impl TimerBar {
    pub fn remaining(&self, now: GameTime) -> f32 {
        let at = match self.state {
            BarState::Canceled { at } => now.min(at),
            _ => now,
        };
        self.ends_at.secs_since(at).max(0.0)
    }

    /// What the bar fills over: its lead-in, else its whole run
    pub fn total_secs(&self) -> f32 {
        if self.show_at_secs > 0.0 {
            self.show_at_secs
        } else {
            self.ends_at.secs_since(self.started_at).max(0.0)
        }
    }

    /// 1 = full, 0 = at zero
    pub fn fraction(&self, now: GameTime) -> f32 {
        let total = self.total_secs();
        if total > 0.0 {
            (self.remaining(now) / total).min(1.0)
        } else {
            0.0
        }
    }

    pub fn is_visible(&self, now: GameTime) -> bool {
        !self.display_targets.is_empty() && (self.show_at_secs <= 0.0 || self.remaining(now) <= self.show_at_secs)
    }
}

impl ActiveTimer {
    fn bar(&self, now: NaiveDateTime) -> TimerBar {
        let state = match self.dropped_at {
            Some(at) => BarState::Canceled {
                at: GameTime::from_log(at),
            },
            None if self.is_held(now) => BarState::Held,
            None => BarState::Running,
        };
        let window_secs = self.window_secs();
        let has_forecast = self.model || self.block != 0 || window_secs > 0.0;
        let named = |name| Some(resolve(name)).filter(|n| !n.is_empty());
        TimerBar {
            id: self.id().to_string(),
            instance: self.instance_id,
            name: self.look.name.clone(),
            source_name: self.trigger_context.and_then(|c| named(c.source_name)),
            target_name: self.trigger_context.and_then(|c| named(c.target_name)),
            color: self.look.color,
            icon_ability_id: self.look.icon_ability_id,
            started_at: GameTime::from_log(self.started_at),
            ends_at: GameTime::from_log(self.shown_end()),
            state,
            display_targets: self
                .look
                .display_targets
                .iter()
                .copied()
                .filter(|target| *target != TimerDisplayTarget::None)
                .collect(),
            show_at_secs: self.look.show_at_secs,
            show_at_from_pref: self.look.show_at_from_pref,
            forecast: has_forecast.then_some(BarForecast {
                window_secs,
                shared_turn: (self.block != 0).then_some(self.block),
                predicted: self.model,
            }),
        }
    }
}

impl TimerManager {
    /// In no particular order; timers hidden for the player's role are left out
    pub fn bars(&self, now: GameTime) -> Vec<TimerBar> {
        self.run
            .active_timers
            .values()
            .filter(|timer| !timer.role_hidden)
            .map(|timer| timer.bar(now.naive()))
            .filter(|bar| bar.state != BarState::Running || bar.remaining(now) > 0.0)
            .collect()
    }
}
