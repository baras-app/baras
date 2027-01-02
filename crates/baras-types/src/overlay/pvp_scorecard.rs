use crate::Color;
use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PvpScorecardOverlayConfig {
    #[serde(default = "default_true")]
    pub show_title: bool,
    #[serde(default, skip_serializing, rename = "font_scale")]
    pub legacy_font_scale: Option<f32>,
    #[serde(default, skip_serializing, rename = "font_color")]
    pub legacy_font_color: Option<Color>,
    /// `None` follows the overlay's text color
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_color: Option<Color>,
    #[serde(default, skip_serializing, rename = "dynamic_background")]
    pub legacy_dynamic_background: Option<bool>,
}

impl Default for PvpScorecardOverlayConfig {
    fn default() -> Self {
        Self {
            show_title: true,
            legacy_font_scale: None,
            legacy_font_color: None,
            label_color: None,
            legacy_dynamic_background: None,
        }
    }
}
