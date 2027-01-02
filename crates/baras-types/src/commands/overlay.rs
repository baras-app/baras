use std::collections::HashSet;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OverlayStatus {
    pub enabled: HashSet<String>,
    pub overlays_visible: bool,
    pub move_mode: bool,
    pub rearrange_mode: bool,
    #[serde(default)]
    pub auto_hidden: bool,
    #[serde(default)]
    pub raid_auto_hidden: bool,
    #[serde(default)]
    pub offscreen: Vec<String>,
}

/// A monitor, in the coordinates overlay positions use
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub is_primary: bool,
}
