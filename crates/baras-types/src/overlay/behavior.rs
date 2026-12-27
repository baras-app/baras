use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayBehavior {
    #[serde(default = "default_true")]
    pub overlays_visible: bool,
    #[serde(default)]
    pub hide_when_not_live: bool,
    #[serde(default)]
    pub hide_during_conversations: bool,
    #[serde(default)]
    pub hide_out_of_combat: bool,
    #[serde(default = "default_hide_out_of_combat_secs")]
    pub hide_out_of_combat_secs: u16,
    /// Config keys of the overlays it leaves open
    #[serde(default)]
    pub keep_out_of_combat: Vec<String>,
    /// A fight clicked in the Data Explorer shows until the next one starts
    #[serde(default)]
    pub follow_data_explorer: bool,
    /// Cooldown ready pulse and timer emphasis flash; opt-in
    #[serde(default)]
    pub animations: bool,
    /// Effects, cooldowns, DoT tracker, boss health, raid frames
    #[serde(default = "default_true")]
    pub icon_wipe: bool,
}

fn default_hide_out_of_combat_secs() -> u16 {
    15
}

impl Default for OverlayBehavior {
    fn default() -> Self {
        Self {
            overlays_visible: true,
            hide_when_not_live: false,
            hide_during_conversations: false,
            hide_out_of_combat: false,
            hide_out_of_combat_secs: default_hide_out_of_combat_secs(),
            keep_out_of_combat: Vec::new(),
            follow_data_explorer: false,
            animations: false,
            icon_wipe: true,
        }
    }
}
