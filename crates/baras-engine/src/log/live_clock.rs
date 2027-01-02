use std::time::{Duration, Instant};

use crate::game_time::GameTime;
use jiff::SignedDuration;

/// The game's time between two lines: the last one known, carried on by the monotonic clock. The system's time of day
/// can differ from the game's and never comes in.
#[derive(Debug, Clone, Copy)]
pub struct LiveClock {
    game: GameTime,
    at: Instant,
}

impl LiveClock {
    pub fn new(game: GameTime, at: Instant) -> Self {
        Self { game, at }
    }

    pub fn now(&self, at: Instant) -> GameTime {
        later(self.game, at.saturating_duration_since(self.at))
    }

    /// A line read at `at`. One that comes late does not turn the clock back
    pub fn line(&mut self, line: GameTime, at: Instant) -> GameTime {
        let now = self.now(at).max(line);
        *self = Self::new(now, at);
        now
    }
}

pub(super) fn later(time: GameTime, by: Duration) -> GameTime {
    SignedDuration::try_from(by)
        .ok()
        .and_then(|by| time.checked_add(by))
        .unwrap_or(time)
}
