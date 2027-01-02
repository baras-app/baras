use crate::game_time::GameTime;
use serde::{Deserialize, Serialize};

/// Both only move forward
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct EngineClock {
    /// What bars, effects, combat time and timeouts go by
    now: Option<GameTime>,
    /// The last line's time: all the log has shown so far
    known: Option<GameTime>,
}

impl EngineClock {
    pub fn now(&self) -> Option<GameTime> {
        self.now
    }

    pub fn known(&self) -> Option<GameTime> {
        self.known
    }

    pub fn line(&mut self, at: GameTime) {
        self.known = self.known.max(Some(at));
        self.advance(at);
    }

    /// The time it is then
    pub fn advance(&mut self, now: GameTime) -> GameTime {
        let now = self.now.map_or(now, |old| old.max(now));
        self.now = Some(now);
        now
    }
}
