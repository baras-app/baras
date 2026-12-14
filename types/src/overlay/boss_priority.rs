//! Boss priority overlay: the boss's next major cast and its ability cooldowns

use crate::Color;
use crate::serde_defaults::{default_scaling_factor, default_true};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BossPriorityOverlayConfig {
    /// The ability rows under the countdown bar; off = the bar alone
    #[serde(default = "default_true")]
    pub show_list: bool,
    /// The countdown bar empties toward the cast like a timer, instead of filling
    pub drain: bool,
    /// Draw nothing while the boss has no ability it can cast (a phase it sits out)
    #[serde(default = "default_true")]
    pub hide_in_downtime: bool,
    pub countdown_color: Color,
    /// Outline of the current cast's bar and the next pick's row
    pub highlight_color: Color,
    /// Outline around equal-priority groups
    #[serde(default = "default_true")]
    pub show_border: bool,
    pub border_color: Color,
    pub bar_gradient: bool,
    #[serde(default = "default_scaling_factor")]
    pub font_scale: f32,
    /// Background shrinks to fit the content
    pub dynamic_background: bool,
}

impl Default for BossPriorityOverlayConfig {
    fn default() -> Self {
        Self {
            show_list: true,
            drain: false,
            hide_in_downtime: true,
            countdown_color: [120, 200, 255, 255],
            highlight_color: [255, 210, 90, 255],
            show_border: true,
            border_color: [150, 150, 150, 160],
            bar_gradient: false,
            font_scale: 1.0,
            dynamic_background: false,
        }
    }
}
