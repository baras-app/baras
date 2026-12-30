use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    Compact,
    #[default]
    Standard,
    Comfortable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    /// Frontend `theme.rs` id; empty is dark, "auto" follows the system
    pub theme: String,
    /// "protanopia" | "deuteranopia" | "tritanopia"; empty leaves metric colors as themed
    pub color_vision: String,
    /// Percent
    pub ui_scale: u16,
    /// Empty is the built-in stack
    pub ui_font: String,
    /// Empty is the built-in stack
    pub numbers_font: String,
    pub density: Density,
    pub clock_12h: bool,
    /// Data Explorer pulls: time since entering the instance instead of the clock
    pub start_since_entry: bool,
    /// Also on whenever the system asks for it
    pub reduce_motion: bool,
    pub show_tips: bool,
    /// Never on overlays
    pub show_item_rating: bool,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            theme: String::new(),
            color_vision: String::new(),
            ui_scale: 100,
            ui_font: String::new(),
            numbers_font: String::new(),
            density: Density::Standard,
            clock_12h: false,
            start_since_entry: false,
            reduce_motion: false,
            show_tips: true,
            show_item_rating: true,
        }
    }
}
