use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OverlayBehavior {
    #[serde(default = "default_true")]
    pub overlays_visible: bool,
    #[serde(default)]
    pub hide_when_not_live: bool,
    #[serde(default)]
    pub hide_during_conversations: bool,
    /// Cooldown ready pulse and timer emphasis flash; opt-in
    #[serde(default)]
    pub animations: bool,
    /// Effects, cooldowns, DoT tracker, boss health, raid frames
    #[serde(default = "default_true")]
    pub icon_wipe: bool,
}

impl Default for OverlayBehavior {
    fn default() -> Self {
        Self {
            overlays_visible: true,
            hide_when_not_live: false,
            hide_during_conversations: false,
            animations: false,
            icon_wipe: true,
        }
    }
}
