use std::time::Duration;

use chrono::NaiveDateTime;

use crate::context::CueState;
use crate::dsl::AudioConfig;

mod shown;
mod shown_bar;
mod trigger_context;

#[cfg(test)]
mod shown_tests;

pub use shown::{BarChange, ShownBar};
pub use trigger_context::TriggerContext;

#[derive(Debug, Clone)]
pub struct ActiveTimer {
    pub definition_id: String,
    pub name: String,

    // ─── Entities (optional, for targeted timers) ───────────────────────────
    pub instance_id: Option<i64>,

    // ─── Timing (game time from combat log) ─────────────────────────────────
    pub started_at: NaiveDateTime,
    pub expires_at: NaiveDateTime,

    /// Moved by the boss model for model-driven bars
    pub duration: Duration,
    /// The authored duration: every restart starts from it
    base_duration: Duration,

    // ─── State ──────────────────────────────────────────────────────────────
    pub repeat_count: u8,
    pub max_repeats: u8,
    pub alert_on_expire: bool,

    /// None = use timer name
    pub alert_text: Option<String>,

    /// Live-updating alert during the final N seconds (alert_on == Countdown)
    pub alert_countdown_secs: Option<f32>,

    // ─── Display (cached from definition) ───────────────────────────────────
    pub color: [u8; 4],
    pub icon_ability_id: Option<u64>,
    pub triggers_timer: Option<String>,
    pub show_on_raid_frames: bool,

    /// 0 = always show
    pub show_at_secs: f32,
    /// The lead-in is the player's own preference: overlay-wide lead-in settings leave it alone
    pub show_at_from_pref: bool,
    pub focus: baras_types::FocusMode,

    // ─── Audio (countdown tracking) ───────────────────────────────────────
    pub(super) cue: CueState,
    /// Another countdown had the turn: this one stays silent for the run, and having spoken nothing the bar stays
    /// free to follow its forecast
    pub(super) countdown_skipped: bool,

    /// 0 = disabled, 1-10
    pub countdown_start: u8,
    pub countdown_voice: String,
    pub audio_enabled: bool,
    pub audio_file: Option<String>,

    /// Seconds before expiration (0 = on expiration)
    pub audio_offset: u8,

    /// Empty = alerts only
    pub display_targets: Vec<crate::timers::TimerDisplayTarget>,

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
    pub fn new(
        definition_id: String,
        name: String,
        instance_id: Option<i64>,
        event_timestamp: NaiveDateTime,
        duration: Duration,
        max_repeats: u8,
        color: [u8; 4],
        icon_ability_id: Option<u64>,
        triggers_timer: Option<String>,
        show_on_raid_frames: bool,
        show_at_secs: f32,
        audio: &AudioConfig,
        display_targets: Vec<crate::timers::TimerDisplayTarget>,
        alert_on_expire: bool,
        alert_text: Option<String>,
        alert_countdown_secs: Option<f32>,
        role_hidden: bool,
        trigger_context: Option<TriggerContext>,
    ) -> Self {
        let expires_at = event_timestamp + chrono::Duration::milliseconds(duration.as_millis() as i64);

        Self {
            definition_id,
            name,
            instance_id,
            started_at: event_timestamp,
            expires_at,
            duration,
            base_duration: duration,
            repeat_count: 0,
            max_repeats,
            alert_on_expire,
            alert_text,
            alert_countdown_secs,
            color,
            icon_ability_id,
            triggers_timer,
            show_on_raid_frames,
            show_at_secs,
            show_at_from_pref: false,
            focus: baras_types::FocusMode::Auto,
            cue: CueState::default(),
            countdown_skipped: false,
            countdown_start: audio.countdown_start,
            countdown_voice: audio.countdown_voice.clone().unwrap_or_else(|| "Amy".to_string()),
            audio_enabled: audio.enabled,
            audio_file: audio.file.clone(),
            audio_offset: audio.offset,
            display_targets,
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

    pub(crate) fn refresh(&mut self, event_timestamp: NaiveDateTime) {
        self.started_at = event_timestamp;
        self.duration = self.base_duration;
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
        if self.repeat_count >= self.max_repeats {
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
        self.display_targets.contains(&target)
    }

    /// `show_at_secs` 0 = always
    pub fn is_visible_at(remaining: f32, show_at_secs: f32) -> bool {
        show_at_secs <= 0.0 || remaining <= show_at_secs
    }

    pub(crate) fn can_repeat(&self) -> bool {
        self.max_repeats > 0 && self.repeat_count < self.max_repeats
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
