use chrono::NaiveDateTime;

/// A moment on the game's own clock (local time, no zone). Never made from the system clock
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GameTime(NaiveDateTime);

impl GameTime {
    pub fn from_log(at: NaiveDateTime) -> Self {
        Self(at)
    }

    pub fn naive(self) -> NaiveDateTime {
        self.0
    }

    /// Negative when `earlier` is the later one
    pub fn secs_since(self, earlier: GameTime) -> f32 {
        (self.0 - earlier.0).num_milliseconds() as f32 / 1000.0
    }
}
