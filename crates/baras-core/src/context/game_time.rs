use chrono::{NaiveDateTime, Timelike};

/// A moment on the game's own clock (local time, no zone). Never made from the system clock
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GameTime(NaiveDateTime);

impl GameTime {
    pub fn from_log(at: NaiveDateTime) -> Self {
        Self(at)
    }

    pub fn naive(self) -> NaiveDateTime {
        self.0
    }

    /// File names and the history go by whole seconds, the log by milliseconds
    pub fn whole_second(self) -> Self {
        Self(self.0.with_nanosecond(0).unwrap_or(self.0))
    }

    /// ISO 8601 in whole seconds, without a zone
    pub fn iso(self) -> String {
        self.0.format("%Y-%m-%dT%H:%M:%S").to_string()
    }

    /// Negative when `earlier` is the later one
    pub fn secs_since(self, earlier: GameTime) -> f32 {
        (self.0 - earlier.0).num_milliseconds() as f32 / 1000.0
    }
}
