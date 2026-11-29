//! Main app window display preferences (overlays have their own, in `overlay`)

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    /// Theme id (the frontend's `theme.rs`); empty is dark, "auto" follows the system
    pub theme: String,
    /// "protanopia" | "deuteranopia" | "tritanopia"; empty leaves metric colors as themed
    pub color_vision: String,
}
