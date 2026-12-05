//! When overlays show at all; independent of profiles

use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OverlayBehavior {
    #[serde(default = "default_true")]
    pub overlays_visible: bool,
    /// Auto-hide overlays when not in a live session (historical, logged out, etc.)
    #[serde(default)]
    pub hide_when_not_live: bool,
    /// Auto-hide overlays when local player is in a conversation
    #[serde(default)]
    pub hide_during_conversations: bool,
}

impl Default for OverlayBehavior {
    fn default() -> Self {
        Self {
            overlays_visible: true,
            hide_when_not_live: false,
            hide_during_conversations: false,
        }
    }
}
