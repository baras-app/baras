use serde::{Deserialize, Serialize};

use crate::serde_defaults::default_true;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimerDisplay {
    /// Off is the opt-out: no model, fixed bars, the timers as they were before the rework
    #[serde(default = "default_true")]
    pub dynamic_timers: bool,
    /// Shaded window, hold at zero and slot freeze in the last 10s. Off shows the raw forecast.
    /// Not a user setting: tests and tools turn it off
    #[serde(skip, default = "default_true")]
    pub smooth_model_bars: bool,
    /// For one GCD, dimmed with an X. Off removes it at once
    #[serde(default = "default_true")]
    pub show_cancelled: bool,
    #[serde(default = "default_block_sound")]
    pub block_sound: String,
    /// 0 = no countdown
    #[serde(default = "default_block_countdown")]
    pub block_countdown: u8,
}

fn default_block_countdown() -> u8 {
    3
}

fn default_block_sound() -> String {
    "Alert.mp3".to_string()
}

impl Default for TimerDisplay {
    fn default() -> Self {
        Self {
            dynamic_timers: true,
            smooth_model_bars: true,
            show_cancelled: true,
            block_sound: default_block_sound(),
            block_countdown: default_block_countdown(),
        }
    }
}
