//! Challenge overlay

use crate::Color;
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Challenge Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Layout direction for challenge cards
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeLayout {
    /// Stack challenges vertically (default)
    #[default]
    Vertical,
    /// Arrange challenges horizontally
    Horizontal,
}

/// Column display mode for individual challenges
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeColumns {
    /// Show total value and percent
    TotalPercent,
    /// Show total value and per-second rate
    TotalPerSecond,
    /// Show per-second rate and percent (default)
    #[default]
    PerSecondPercent,
    /// Show only total value
    TotalOnly,
    /// Show only per-second rate
    PerSecondOnly,
    /// Show only percent
    PercentOnly,
}

/// Card layout of the challenge overlay. Bar style (colors, gradient, spacing,
/// font scale, footer, ...) is shared with the metric overlays: the
/// `"challenges"` entry of `OverlaySettings::appearances` over the global
/// `metric_*` options.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChallengeOverlayConfig {
    /// Layout direction for challenge cards
    #[serde(default)]
    pub layout: ChallengeLayout,
    /// Full cards move mode shows (1 - 8), so the window can be sized for
    /// that many; cards keep their scale either way
    #[serde(default = "default_cards")]
    pub cards: u8,
    /// Pre-`cards` Sized to Fit, 0 = auto; read once by `migrate_challenge_scale`
    #[serde(default, skip_serializing, rename = "visible_challenges")]
    pub legacy_visible_challenges: Option<u8>,
    /// Anchor cards to the far edge of the stacking axis: right edge in
    /// horizontal layout, bottom edge in vertical.
    #[serde(default)]
    pub stack_from_end: bool,
    /// Pre-shared-style fields; read once by `migrate_legacy`
    #[serde(default, skip_serializing, flatten)]
    pub legacy: LegacyChallengeStyle,
}

/// The challenge overlay's own bar style before it followed the metric overlays
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LegacyChallengeStyle {
    pub font_color: Option<Color>,
    pub default_bar_color: Option<Color>,
    pub show_footer: Option<bool>,
    pub show_duration: Option<bool>,
    pub show_background_bar: Option<bool>,
    pub font_scale: Option<f32>,
    pub dynamic_background: Option<bool>,
    pub bar_gradient: Option<bool>,
    /// Pixels; negative = written before `bar_gap` existed
    pub bar_gap: Option<f32>,
    /// Pre-`bar_gap` gap as a fraction of bar height
    pub bar_spacing_ratio: Option<f32>,
}

fn default_cards() -> u8 {
    2
}

impl Default for ChallengeOverlayConfig {
    fn default() -> Self {
        Self {
            layout: ChallengeLayout::Vertical,
            cards: default_cards(),
            legacy_visible_challenges: None,
            stack_from_end: false,
            legacy: LegacyChallengeStyle::default(),
        }
    }
}
