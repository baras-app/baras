use std::fmt;
use std::ops::{Add, AddAssign, Sub};
use std::time::Duration;

use chrono::{NaiveDateTime, TimeDelta, Timelike};
use serde::{Deserialize, Serialize};

const ISO: &str = "%Y-%m-%dT%H:%M:%S";

/// A moment on the game's own clock (local time, no zone). Never made from the system clock
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GameTime(NaiveDateTime);

impl GameTime {
    pub(crate) const MAX: Self = Self(NaiveDateTime::MAX);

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

    /// Since 1970, with the local time taken at face value: what the recorded rows hold
    pub fn millis(self) -> i64 {
        self.0.and_utc().timestamp_millis()
    }

    /// ISO 8601 in whole seconds, without a zone
    pub fn iso(self) -> String {
        self.0.format(ISO).to_string()
    }

    /// Inverse of [`Self::iso`]
    pub fn from_iso(iso: &str) -> Option<Self> {
        NaiveDateTime::parse_from_str(iso, ISO).ok().map(Self)
    }

    pub(crate) fn checked_add(self, by: TimeDelta) -> Option<Self> {
        self.0.checked_add_signed(by).map(Self)
    }

    pub(crate) fn plus_secs(self, secs: i64) -> Self {
        TimeDelta::try_seconds(secs)
            .and_then(|by| self.checked_add(by))
            .unwrap_or(self)
    }

    /// Cut to whole seconds, negative when `earlier` is the later one
    pub(crate) fn whole_secs_since(self, earlier: GameTime) -> i64 {
        (self.0 - earlier.0).num_seconds()
    }

    /// Negative when `earlier` is the later one
    pub fn secs_since(self, earlier: GameTime) -> f32 {
        (self.0 - earlier.0).num_milliseconds() as f32 / 1000.0
    }
}

impl fmt::Display for GameTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl Sub for GameTime {
    type Output = TimeDelta;

    fn sub(self, earlier: Self) -> TimeDelta {
        self.0 - earlier.0
    }
}

impl Add<TimeDelta> for GameTime {
    type Output = Self;

    fn add(self, by: TimeDelta) -> Self {
        Self(self.0 + by)
    }
}

impl Add<Duration> for GameTime {
    type Output = Self;

    fn add(self, by: Duration) -> Self {
        Self(self.0 + by)
    }
}

impl AddAssign<TimeDelta> for GameTime {
    fn add_assign(&mut self, by: TimeDelta) {
        self.0 += by;
    }
}

impl Sub<TimeDelta> for GameTime {
    type Output = Self;

    fn sub(self, by: TimeDelta) -> Self {
        Self(self.0 - by)
    }
}
