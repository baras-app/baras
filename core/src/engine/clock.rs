use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

/// Both only move forward
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct EngineClock {
    /// What bars, effects, combat time and timeouts go by
    now: Option<NaiveDateTime>,
    /// The last line's time: all the log has shown so far
    known: Option<NaiveDateTime>,
}

impl EngineClock {
    pub fn now(&self) -> Option<NaiveDateTime> {
        self.now
    }

    pub fn known(&self) -> Option<NaiveDateTime> {
        self.known
    }

    pub fn line(&mut self, at: NaiveDateTime) {
        self.known = self.known.max(Some(at));
        self.advance(at);
    }

    /// The time it is then
    pub fn advance(&mut self, now: NaiveDateTime) -> NaiveDateTime {
        let now = self.now.map_or(now, |old| old.max(now));
        self.now = Some(now);
        now
    }
}
