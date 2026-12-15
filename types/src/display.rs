//! Main app window display preferences (overlays have their own, in `overlay`)

use serde::{Deserialize, Serialize};

/// Vertical spacing of table rows and list items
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
    /// Theme id (the frontend's `theme.rs`); empty is dark, "auto" follows the system
    pub theme: String,
    /// "protanopia" | "deuteranopia" | "tritanopia"; empty leaves metric colors as themed
    pub color_vision: String,
    /// Whole-window zoom in percent
    pub ui_scale: u16,
    /// Installed font family for interface text; empty is the built-in stack
    pub ui_font: String,
    /// Installed font family for numbers and code; empty is the built-in stack
    pub numbers_font: String,
    pub density: Density,
    /// 12-hour clock times (9:05 PM) instead of 24-hour (21:05)
    pub clock_12h: bool,
    /// Drop animations and transitions (also on whenever the system asks for it)
    pub reduce_motion: bool,
    /// A tip of the day card when the app starts
    pub show_tips: bool,
    /// Item rating after player names in the app and on share cards (never on overlays)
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
            reduce_motion: false,
            show_tips: true,
            show_item_rating: true,
        }
    }
}
