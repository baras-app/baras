use crate::Color;
use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Timer Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimerOverlayConfig {
    #[serde(default = "default_timer_bar_color")]
    pub default_bar_color: Color,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    #[serde(default = "default_true")]
    pub sort_by_remaining: bool,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
    #[serde(default)]
    pub stack_from_bottom: bool,
    /// Pre-merge Bar Border: read once by `migrate_bar_border`
    #[serde(default, skip_serializing, rename = "show_border")]
    pub legacy_show_border: Option<bool>,
    #[serde(default, skip_serializing, rename = "border_color")]
    pub legacy_border_color: Option<Color>,
    #[serde(default, skip_serializing, rename = "bar_gradient")]
    pub legacy_bar_gradient: Option<bool>,
    /// 0 = off
    #[serde(default = "default_emphasize_under_secs")]
    pub emphasize_under_secs: f32,
    #[serde(default)]
    pub lead_in: LeadIn,
}

/// A lead-in set on the timer itself always wins
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeadIn {
    #[default]
    AsDesigned,
    ShowAll,
    /// Bars shown from the start appear here
    Within(u16),
}

impl LeadIn {
    /// 0 = from the start
    pub fn show_at(self, show_at: f32, from_pref: bool) -> f32 {
        match self {
            _ if from_pref => show_at,
            Self::AsDesigned => show_at,
            Self::ShowAll => 0.0,
            Self::Within(n) if show_at <= 0.0 => f32::from(n),
            Self::Within(n) => show_at.min(f32::from(n)),
        }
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
pub(crate) fn default_overlay_border_color() -> Color {
    [128, 128, 128, 255]
}

impl Default for TimerOverlayConfig {
    fn default() -> Self {
        Self {
            default_bar_color: default_timer_bar_color(),
            legacy_font_color: None,
            sort_by_remaining: true,
            legacy_font_scale: None,
            legacy_dynamic_background: None,
            stack_from_bottom: false,
            legacy_show_border: None,
            legacy_border_color: None,
            legacy_bar_gradient: None,
            emphasize_under_secs: default_emphasize_under_secs(),
            lead_in: LeadIn::AsDesigned,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Alerts Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertsOverlayConfig {
    /// 18 on new installs; configs saved without it keep 12
    /// Pre-Scale size in px: read once by `migrate_own_text_sizes`
    #[serde(default, skip_serializing, rename = "font_size")]
    pub legacy_font_size: Option<u8>,
    #[serde(default = "default_alerts_duration")]
    pub default_duration: f32,
    #[serde(default = "default_alerts_fade_duration")]
    pub fade_duration: f32,
    #[serde(default = "default_true")]
    pub show_icons: bool,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
    /// Off on new installs; configs saved before it keep their window
    #[serde(default = "default_true")]
    pub show_window: bool,
}

/// Alert text at 100% Scale
pub const ALERTS_BASE_FONT_SIZE: f32 = 18.0;
fn default_alerts_duration() -> f32 {
    5.0
}
fn default_alerts_fade_duration() -> f32 {
    1.0
}

impl Default for AlertsOverlayConfig {
    fn default() -> Self {
        Self {
            legacy_font_size: None,
            default_duration: default_alerts_duration(),
            fade_duration: default_alerts_fade_duration(),
            show_icons: true,
            legacy_dynamic_background: None,
            show_window: false,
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
    fn missing_setting_reads_as_designed() {
        let cfg: super::TimerOverlayConfig = toml::from_str("").unwrap();
        assert_eq!(cfg.lead_in, LeadIn::AsDesigned);
        let cfg: super::TimerOverlayConfig = toml::from_str("lead_in = { within = 15 }").unwrap();
        assert_eq!(cfg.lead_in, LeadIn::Within(15));
    }
}
