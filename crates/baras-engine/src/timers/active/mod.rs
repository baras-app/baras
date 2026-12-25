use std::sync::Arc;
use std::time::Duration;

use baras_types::AlertTrigger;
use chrono::NaiveDateTime;

use super::audio::cues::format_alert_text;
use super::definition::LoadedTimer;
use super::preferences::TimerLook;
use crate::cue::CueState;
use crate::dsl::seconds;

mod shown;
mod shown_bar;
mod trigger_context;

#[cfg(test)]
mod shown_tests;

pub use shown::{BarChange, ShownBar};
pub use trigger_context::TriggerContext;

#[derive(Debug, Clone)]
pub struct ActiveTimer {
    /// As it was when the timer started: a reload changes only the next one
    pub(super) def: Arc<LoadedTimer>,
    /// With the player's preferences, the placeholders of the name filled in
    pub look: TimerLook,

    /// The log id of the caster or target it runs per
    pub instance_id: Option<i64>,

    // ─── Timing (game time from combat log) ─────────────────────────────────
    pub started_at: NaiveDateTime,
    pub expires_at: NaiveDateTime,

    /// Moved by the boss model for model-driven bars
    pub duration: Duration,

    // ─── State ──────────────────────────────────────────────────────────────
    pub repeat_count: u8,

    // ─── Audio (countdown tracking) ───────────────────────────────────────
    pub(super) cue: CueState,
    /// Another countdown had the turn: this one stays silent for the run, and having spoken nothing the bar stays
    /// free to follow its forecast
    pub(super) countdown_skipped: bool,

    /// Still ticks/chains/expires, but produces no visual or audio output
    pub role_hidden: bool,

    // ─── State ──────────────────────────────────────────────────────────────
    /// "Smooth model-driven bars" on; `None` shows `expires_at` as is
    pub shown: Option<ShownBar>,
    /// A fixed timer's authored window before its zero (zero without one; cosmetic only)
    pub(crate) fixed_window: chrono::Duration,
    /// A model-driven bar not yet moved to the model's answer (started on a signal after the forecast)
    pub(crate) forecast_pending: bool,
    /// `wait_for_ability` with the model on
    pub model: bool,
    /// The slot the boss model sees this bar's ability share with equal-priority ones: a random pick decides
    pub(crate) tie_slot: Option<NaiveDateTime>,
    /// Bars with the same nonzero id share one slot in the latest forecast
    pub(crate) tie: u8,
    /// 0 = none. The boss's pool of equal-priority abilities ready together; the bar leaves it by its own cast
    /// (display only)
    pub block: u8,
    /// Since when the bar's forecast has been far out of its block
    pub(crate) away_since: Option<NaiveDateTime>,

    /// The shown bar's hold ran out (or its cast came)
    over: bool,

    /// Its slot shows an X until one GCD later
    pub(crate) dropped_at: Option<NaiveDateTime>,

    /// The expiry cue fired at the cue point: the real expiry stays silent
    pub shown_expiry_fired: bool,
    pub trigger_context: Option<TriggerContext>,
}

impl ActiveTimer {
    pub(super) fn start(
        def: Arc<LoadedTimer>,
        look: TimerLook,
        instance_id: Option<i64>,
        at: NaiveDateTime,
        trigger_context: Option<TriggerContext>,
        role_hidden: bool,
    ) -> Self {
        let duration = seconds::duration(def.duration_secs);
        Self {
            look: TimerLook {
                name: format_alert_text(&look.name, trigger_context.as_ref()),
                ..look
            },
            def,
            instance_id,
            started_at: at,
            expires_at: at + chrono::Duration::milliseconds(duration.as_millis() as i64),
            duration,
            repeat_count: 0,
            cue: CueState::default(),
            countdown_skipped: false,
            role_hidden,
            shown: None,
            fixed_window: chrono::Duration::zero(),
            forecast_pending: false,
            model: false,
            tie_slot: None,
            tie: 0,
            block: 0,
            away_since: None,
            over: false,
            dropped_at: None,
            shown_expiry_fired: false,
            trigger_context,
        }
    }

    /// Its definition's
    pub fn id(&self) -> &str {
        &self.def.id
    }

    pub(super) fn alerts_on_expire(&self) -> bool {
        self.look.alert_on == AlertTrigger::OnExpire
    }

    pub(super) fn voice(&self) -> &str {
        self.look.countdown_voice.as_deref().unwrap_or("Amy")
    }

    pub(crate) fn refresh(&mut self, event_timestamp: NaiveDateTime) {
        self.started_at = event_timestamp;
        self.duration = seconds::duration(self.def.duration_secs);
        self.expires_at = event_timestamp + chrono::Duration::milliseconds(self.duration.as_millis() as i64);
        self.cue = CueState::default();
        self.countdown_skipped = false;
        self.shown_expiry_fired = false;
        self.over = false;
        self.dropped_at = None;
        self.tie_slot = None;
        self.tie = 0;
        self.block = 0;
        self.away_since = None;
        if let Some(shown) = &mut self.shown {
            shown.reset(event_timestamp, self.expires_at);
        }
    }

    /// Returns false if max repeats reached
    pub(crate) fn repeat(&mut self, event_timestamp: NaiveDateTime) -> bool {
        if !self.can_repeat() {
            return false;
        }

        self.repeat_count += 1;
        self.refresh(event_timestamp);
        true
    }

    /// A shown bar ends when its hold runs out or its cast comes; a dropped one leaves after its X, never through
    /// expiry
    pub(crate) fn has_expired(&self, current_game_time: NaiveDateTime) -> bool {
        match &self.shown {
            _ if self.dropped_at.is_some() => false,
            Some(_) => self.over,
            None => current_game_time >= self.expires_at,
        }
    }

    pub fn remaining_secs(&self, current_game_time: NaiveDateTime) -> f32 {
        let remaining = self.expires_at.signed_duration_since(current_game_time);
        (remaining.num_milliseconds().max(0) as f32) / 1000.0
    }

    pub fn displays_on(&self, target: crate::timers::TimerDisplayTarget) -> bool {
        self.look.display_targets.contains(&target)
    }

    pub(crate) fn can_repeat(&self) -> bool {
        self.repeat_count < self.def.repeats
    }
}

pub(super) fn secs_until(end: NaiveDateTime, now: NaiveDateTime) -> f32 {
    (end.signed_duration_since(now).num_milliseconds().max(0) as f32) / 1000.0
}

/// The log id of the caster or target the timer is tracked per, `None` for shared timers
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TimerKey {
    pub definition_id: String,
    pub instance_id: Option<i64>,
}

impl TimerKey {
    pub fn new(definition_id: &str, instance_id: Option<i64>) -> Self {
        Self {
            definition_id: definition_id.to_string(),
            instance_id,
        }
    }
}
