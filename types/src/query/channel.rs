use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChannelOutcome {
    Full,
    /// Ended early by the player; not a mistake in itself, some rotations clip on purpose
    Clipped,
    /// Ended early by `AbilityInterrupt`
    Interrupted,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChannelPress {
    pub ticks: u8,
    /// Game data, raised when the player's presses regularly land more
    pub full_ticks: u8,
    pub outcome: ChannelOutcome,
    /// At this press's tick interval
    pub expected_secs: f32,
}

impl ChannelPress {
    pub fn is_cut(&self) -> bool {
        self.outcome != ChannelOutcome::Full
    }
}
