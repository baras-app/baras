use crate::Color;
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Challenge Overlay Configuration
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeLayout {
    #[default]
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeColumns {
    TotalPercent,
    TotalPerSecond,
    #[default]
    PerSecondPercent,
    TotalOnly,
    PerSecondOnly,
    PercentOnly,
}

impl ChallengeColumns {
    pub fn shows_total(self) -> bool {
        matches!(self, Self::TotalPercent | Self::TotalPerSecond | Self::TotalOnly)
    }

    pub fn shows_per_second(self) -> bool {
        matches!(
            self,
            Self::PerSecondPercent | Self::TotalPerSecond | Self::PerSecondOnly
        )
    }

    pub fn shows_percent(self) -> bool {
        matches!(self, Self::TotalPercent | Self::PerSecondPercent | Self::PercentOnly)
    }
}

/// Bar style is shared with the metric overlays: the `"challenges"` appearance over the global `metric_*` options
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChallengeOverlayConfig {
    #[serde(default)]
    pub layout: ChallengeLayout,
    /// Cards move mode shows (1 - 8), for sizing the window; cards keep their scale either way
    #[serde(default = "default_cards")]
    pub cards: u8,
    /// 0 = auto; read once by `migrate_challenge_scale`
    #[serde(default, skip_serializing, rename = "visible_challenges")]
    pub legacy_visible_challenges: Option<u8>,
    /// Right edge in horizontal layout, bottom edge in vertical
    #[serde(default)]
    pub stack_from_end: bool,
    #[serde(default, skip_serializing, flatten)]
    pub legacy: LegacyChallengeStyle,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LegacyChallengeStyle {
    pub font_color: Option<Color>,
    pub default_bar_color: Option<Color>,
    pub show_footer: Option<bool>,
    pub show_duration: Option<bool>,
    pub show_background_bar: Option<bool>,
    pub font_scale: Option<f32>,
    pub dynamic_background: Option<bool>,
    pub bar_gradient: Option<bool>,
    /// Negative = written before `bar_gap` existed
    pub bar_gap: Option<f32>,
    /// Fraction of bar height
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
