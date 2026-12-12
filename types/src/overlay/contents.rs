//! What feeds each routable overlay, for the Contents tab in overlay settings

use serde::{Deserialize, Serialize};

/// Enabled timers shown on one timer overlay, and how many bosses they span
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimerTargetCount {
    pub timers: usize,
    pub bosses: usize,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimerOverlayCounts {
    pub timers_a: TimerTargetCount,
    pub timers_b: TimerTargetCount,
}
