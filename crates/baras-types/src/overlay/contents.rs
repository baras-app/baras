use serde::{Deserialize, Serialize};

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
