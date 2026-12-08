//! Timer and alerts overlays

use crate::appearance::default_font_color;
use crate::serde_defaults::{default_scaling_factor, default_true};
use crate::{Color, overlay_colors};
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Timer Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Configuration for the timer bar overlay
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimerOverlayConfig {
    /// Default bar color for timers (individual timers may override)
    #[serde(default = "default_timer_bar_color")]
    pub default_bar_color: Color,
    /// Font color for timer text
    #[serde(default = "default_font_color")]
    pub font_color: Color,
    /// Maximum number of timers to display
    #[serde(default = "default_max_timers")]
    pub max_display: u8,
    /// Sort by remaining time (vs. activation order)
    #[serde(default = "default_true")]
    pub sort_by_remaining: bool,
    /// Font scale multiplier (0.3 - 3.0, default 1.0)
    #[serde(default = "default_scaling_factor")]
    pub font_scale: f32,
    /// When true, background shrinks to fit content instead of filling the window
    #[serde(default)]
    pub dynamic_background: bool,
    /// When true, entries stack from the bottom of the overlay window
    #[serde(default)]
    pub stack_from_bottom: bool,
    /// When true, draw an outline around each timer entry
    #[serde(default = "default_true")]
    pub show_border: bool,
    /// Color of the per-entry border outline
    #[serde(default = "default_timer_border_color")]
    pub border_color: Color,
    /// Fade each bar's fill from its color (left) to a darkened version (right).
    #[serde(default)]
    pub bar_gradient: bool,
    /// A timer's outline flashes as it enters its last this-many seconds; 0 = off
    #[serde(default = "default_emphasize_under_secs")]
    pub emphasize_under_secs: f32,
    /// How long before zero bars appear on this overlay
    #[serde(default)]
    pub lead_in: LeadIn,
    /// Outline the boss's next cast in gold with a NEXT tab
    #[serde(default = "crate::serde_defaults::default_true")]
    pub highlight_next: bool,
}

/// When a timer's bar appears on an overlay. A lead-in the player set on the timer itself always wins
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeadIn {
    /// Each timer's own lead-in (`show_at_secs`)
    #[default]
    AsDesigned,
    /// Every bar from its start
    ShowAll,
    /// No bar earlier than this many seconds before zero; bars shown from the start appear here
    Within(u16),
}

impl LeadIn {
    /// The lead-in a bar uses on this overlay (0 = from the start)
    pub fn show_at(self, show_at: f32, from_pref: bool) -> f32 {
        match self {
            _ if from_pref => show_at,
            Self::AsDesigned => show_at,
            Self::ShowAll => 0.0,
            Self::Within(n) if show_at <= 0.0 => f32::from(n),
            Self::Within(n) => show_at.min(f32::from(n)),
        }
    }

    /// The bar is on screen with `remaining` seconds left
    pub fn shows(self, remaining: f32, show_at: f32, from_pref: bool) -> bool {
        let show_at = self.show_at(show_at, from_pref);
        show_at <= 0.0 || remaining <= show_at
    }
}

/// The timer outline flash is parked for reuse: false hides its setting and never starts it
pub const TIMER_FLASH_ENABLED: bool = false;

pub const MAX_TIMER_EMPHASIS_SECS: f32 = 15.0;

fn default_emphasize_under_secs() -> f32 {
    5.0
}

fn default_timer_bar_color() -> Color {
    [100, 180, 220, 255]
}
fn default_max_timers() -> u8 {
    10
}
fn default_timer_border_color() -> Color {
    default_overlay_border_color()
}

pub(crate) fn default_overlay_border_color() -> Color {
    [128, 128, 128, 255]
}

impl Default for TimerOverlayConfig {
    fn default() -> Self {
        Self {
            default_bar_color: default_timer_bar_color(),
            font_color: overlay_colors::WHITE,
            max_display: 10,
            sort_by_remaining: true,
            font_scale: 1.0,
            dynamic_background: false,
            stack_from_bottom: false,
            show_border: true,
            border_color: default_timer_border_color(),
            bar_gradient: false,
            emphasize_under_secs: default_emphasize_under_secs(),
            lead_in: LeadIn::AsDesigned,
            highlight_next: true,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Alerts Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Configuration for the alerts text overlay
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertsOverlayConfig {
    /// Font size for alert text (default 12)
    #[serde(default = "default_alerts_font_size")]
    pub font_size: u8,
    /// Maximum number of alerts to display at once
    #[serde(default = "default_alerts_max_display")]
    pub max_display: u8,
    /// Seconds to show each alert at full opacity
    #[serde(default = "default_alerts_duration")]
    pub default_duration: f32,
    /// Seconds for fade-out effect after duration expires
    #[serde(default = "default_alerts_fade_duration")]
    pub fade_duration: f32,
    /// Show ability icon to the left of alert text (default true)
    #[serde(default = "default_true")]
    pub show_icons: bool,
    /// When true, background shrinks to fit content instead of filling the window
    #[serde(default)]
    pub dynamic_background: bool,
}

fn default_alerts_font_size() -> u8 {
    12
}
fn default_alerts_max_display() -> u8 {
    5
}
fn default_alerts_duration() -> f32 {
    5.0
}
fn default_alerts_fade_duration() -> f32 {
    1.0
}

impl Default for AlertsOverlayConfig {
    fn default() -> Self {
        Self {
            font_size: default_alerts_font_size(),
            max_display: default_alerts_max_display(),
            default_duration: default_alerts_duration(),
            fade_duration: default_alerts_fade_duration(),
            show_icons: true,
            dynamic_background: false,
        }
    }
}

#[cfg(test)]
mod lead_in_tests {
    use super::LeadIn;

    #[test]
    fn lead_in_rules() {
        // (mode, designed lead-in, from a player preference) -> lead-in used
        let cases = [
            (LeadIn::AsDesigned, 0.0, false, 0.0),
            (LeadIn::AsDesigned, 30.0, false, 30.0),
            (LeadIn::ShowAll, 30.0, false, 0.0),
            (LeadIn::ShowAll, 5.0, true, 5.0),
            (LeadIn::Within(10), 30.0, false, 10.0),
            (LeadIn::Within(10), 5.0, false, 5.0),
            (LeadIn::Within(10), 0.0, false, 10.0),
            (LeadIn::Within(10), 30.0, true, 30.0),
        ];
        for (mode, show_at, from_pref, want) in cases {
            assert_eq!(mode.show_at(show_at, from_pref), want, "{mode:?} {show_at} {from_pref}");
        }
    }

    #[test]
    fn within_shows_held_bar() {
        // a model bar held at zero ("~0") is inside any lead-in
        assert!(LeadIn::Within(10).shows(0.0, 0.0, false));
        assert!(!LeadIn::Within(10).shows(12.0, 0.0, false));
        assert!(LeadIn::ShowAll.shows(500.0, 30.0, false));
    }

    #[test]
    fn missing_setting_reads_as_designed() {
        let cfg: super::TimerOverlayConfig = toml::from_str("").unwrap();
        assert_eq!(cfg.lead_in, LeadIn::AsDesigned);
        let cfg: super::TimerOverlayConfig = toml::from_str("lead_in = { within = 15 }").unwrap();
        assert_eq!(cfg.lead_in, LeadIn::Within(15));
    }
}
