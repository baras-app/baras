//! Overlay status shape

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OverlayStatus {
    /// Config keys of every enabled overlay
    pub enabled: HashSet<String>,
    pub overlays_visible: bool,
    pub move_mode: bool,
    pub rearrange_mode: bool,
    /// Whether overlays are currently suppressed by any auto-hide condition
    #[serde(default)]
    pub auto_hidden: bool,
    /// Config keys of running overlays found off screen when shown
    #[serde(default)]
    pub offscreen: Vec<String>,
}
