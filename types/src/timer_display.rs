//! How model-driven (`wait_for_ability`) timer bars are shown

use serde::{Deserialize, Serialize};

use crate::serde_defaults::default_true;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimerDisplay {
    /// Dynamic boss timers: bars follow the boss model, and the bosses reworked for it use their new
    /// timers. Off is the opt-out: no model, fixed bars, the timers as they were before the rework
    #[serde(default = "default_true")]
    pub dynamic_timers: bool,
    /// Shaded window, hold at zero and slot freeze in the last 10s.
    /// Off shows the raw forecast (the Replay tab's raw view and the scoring tools)
    #[serde(default = "default_true")]
    pub smooth_model_bars: bool,
    /// A canceled bar holds its slot, dimmed with an X, for one GCD. Off removes it at once
    #[serde(default = "default_true")]
    pub show_cancelled: bool,
    /// The one sound a priority block plays for its bars, whatever sounds they have
    #[serde(default = "default_block_sound")]
    pub block_sound: String,
    /// Seconds a priority block counts down to its turn (0 = no countdown)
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
