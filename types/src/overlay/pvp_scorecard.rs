//! PvP scorecard overlay

use crate::appearance::default_font_color;
use crate::serde_defaults::{default_scaling_factor, default_true};
use crate::{Color, overlay_colors};
use serde::{Deserialize, Serialize};

/// Configuration for the local player's PvP scorecard overlay
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PvpScorecardOverlayConfig {
    /// Whether to show the "PvP Scorecard" title and separator
    #[serde(default = "default_true")]
    pub show_title: bool,
    /// Font scale multiplier (0.3 - 3.0, default 1.0)
    #[serde(default = "default_scaling_factor")]
    pub font_scale: f32,
    /// Value color (RGBA)
    #[serde(default = "default_font_color")]
    pub font_color: Color,
    /// Label color (RGBA)
    #[serde(default = "default_font_color")]
    pub label_color: Color,
    /// When true, background shrinks to fit content
    #[serde(default)]
    pub dynamic_background: bool,
}

impl Default for PvpScorecardOverlayConfig {
    fn default() -> Self {
        Self {
            show_title: true,
            font_scale: 1.0,
            font_color: overlay_colors::WHITE,
            label_color: overlay_colors::WHITE,
            dynamic_background: false,
        }
    }
}
