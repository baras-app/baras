use crate::Color;
use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BossPriorityOverlayConfig {
    /// Off = the bar alone
    #[serde(default = "default_true")]
    pub show_list: bool,
    /// Empties toward the cast like a timer, instead of filling
    pub drain: bool,
    /// E.g. a phase it sits out
    #[serde(default = "default_true")]
    pub hide_in_downtime: bool,
    pub countdown_color: Color,
    pub highlight_color: Color,
    #[serde(default = "default_true")]
    pub show_border: bool,
    pub border_color: Color,
    #[serde(default, skip_serializing, rename = "bar_gradient")]
    pub legacy_bar_gradient: Option<bool>,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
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
            legacy_bar_gradient: None,
            legacy_font_scale: None,
            legacy_dynamic_background: None,
        }
    }
}
