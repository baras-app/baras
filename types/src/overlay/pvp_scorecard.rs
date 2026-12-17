//! PvP scorecard overlay

use crate::Color;
use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

/// Configuration for the local player's PvP scorecard overlay
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PvpScorecardOverlayConfig {
    /// Whether to show the "PvP Scorecard" title and separator
    #[serde(default = "default_true")]
    pub show_title: bool,
    /// Pre-`FrameStyle::font_scale` value; read once by `migrate_font_scale`
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    /// Value color (RGBA)
    /// Pre-`FrameStyle::text_color` value; read once by `migrate_text_color`
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    /// Label color (RGBA)
    /// `None` follows the overlay's text color
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_color: Option<Color>,
    /// When true, background shrinks to fit content
    #[serde(default)]
    pub dynamic_background: bool,
}

impl Default for PvpScorecardOverlayConfig {
    fn default() -> Self {
        Self {
            show_title: true,
            legacy_font_scale: None,
            legacy_font_color: None,
            label_color: None,
            dynamic_background: false,
        }
    }
}
