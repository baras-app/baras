//! How one channel press ran, measured from its ticks

use serde::{Deserialize, Serialize};

/// How a channel press ended
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChannelOutcome {
    /// Every tick landed
    Full,
    /// Fewer ticks than a full channel, ended by the player (moved, pressed
    /// something else). Not a mistake in itself: some rotations clip on purpose.
    Clipped,
    /// Fewer ticks than a full channel, ended by `AbilityInterrupt`
    Interrupted,
}

/// One channel press: the ticks it landed against a full channel's
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChannelPress {
    /// Ticks that landed
    pub ticks: u8,
    /// Ticks of a full channel (game data, raised when the player's presses
    /// regularly land more)
    pub full_ticks: u8,
    pub outcome: ChannelOutcome,
    /// Seconds a full channel takes at this press's tick interval
    pub expected_secs: f32,
}

impl ChannelPress {
    /// Ended before every tick landed
    pub fn is_cut(&self) -> bool {
        self.outcome != ChannelOutcome::Full
    }
}
