use std::fmt;
use std::ops::{Add, AddAssign, Sub};
use std::time::Duration;

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize, Serializer};

const ISO: &str = "%Y-%m-%dT%H:%M:%S";
const EPOCH: DateTime = DateTime::constant(1970, 1, 1, 0, 0, 0, 0);

/// A moment on the game's own clock (local time, no zone). Never made from the system clock
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(transparent)]
pub struct GameTime(DateTime);

impl GameTime {
    pub(crate) const MAX: Self = Self(DateTime::MAX);

    pub fn from_log(at: DateTime) -> Self {
        Self(at)
    }

    pub fn naive(self) -> DateTime {
        self.0
    }

    /// File names and the history go by whole seconds, the log by milliseconds
    pub fn whole_second(self) -> Self {
        Self(self.0.with().subsec_nanosecond(0).build().unwrap_or(self.0))
    }

    /// Since 1970, with the local time taken at face value: what the recorded rows hold
    pub fn millis(self) -> i64 {
        self.0.duration_since(EPOCH).as_millis() as i64
    }

    /// Inverse of [`Self::millis`]
    pub fn from_millis(ms: i64) -> Option<Self> {
        let at = Timestamp::from_millisecond(ms).ok()?;
        Some(Self(TimeZone::UTC.to_datetime(at)))
    }

    /// ISO 8601 in whole seconds, without a zone
    pub fn iso(self) -> String {
        self.0.strftime(ISO).to_string()
    }

    /// Inverse of [`Self::iso`]
    pub fn from_iso(iso: &str) -> Option<Self> {
        DateTime::strptime(ISO, iso).ok().map(Self)
    }

    pub(crate) fn checked_add(self, by: SignedDuration) -> Option<Self> {
        self.0.checked_add(by).ok().map(Self)
    }

    pub(crate) fn plus_secs(self, secs: i64) -> Self {
        self.checked_add(SignedDuration::from_secs(secs)).unwrap_or(self)
    }

    /// Cut to whole seconds, negative when `earlier` is the later one
    pub(crate) fn whole_secs_since(self, earlier: GameTime) -> i64 {
        (self - earlier).as_secs()
    }

    /// Negative when `earlier` is the later one
    pub fn millis_since(self, earlier: GameTime) -> i64 {
        (self - earlier).as_millis() as i64
    }

    /// Negative when `earlier` is the later one
    pub fn secs_since(self, earlier: GameTime) -> f32 {
        self.millis_since(earlier) as f32 / 1000.0
    }
}

impl Default for GameTime {
    fn default() -> Self {
        Self(EPOCH)
    }
}

// Saved files and the CLI's output hold 0, 3, 6 or 9 digits after the second; Jiff drops every trailing zero

struct Written {
    at: DateTime,
    separator: char,
}

impl fmt::Display for Written {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { at, separator } = self;
        let (date, time) = (at.date(), at.time());
        let (hour, minute, second) = (time.hour(), time.minute(), time.second());
        write!(f, "{date}{separator}{hour:02}:{minute:02}:{second:02}")?;
        match time.subsec_nanosecond() {
            0 => Ok(()),
            nanos if nanos % 1_000_000 == 0 => write!(f, ".{:03}", nanos / 1_000_000),
            nanos if nanos % 1_000 == 0 => write!(f, ".{:06}", nanos / 1_000),
            nanos => write!(f, ".{nanos:09}"),
        }
    }
}

impl fmt::Display for GameTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(
            &Written {
                at: self.0,
                separator: ' ',
            },
            f,
        )
    }
}

impl Serialize for GameTime {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&Written {
            at: self.0,
            separator: 'T',
        })
    }
}

impl Sub for GameTime {
    type Output = SignedDuration;

    fn sub(self, earlier: Self) -> SignedDuration {
        self.0.duration_since(earlier.0)
    }
}

impl Add<SignedDuration> for GameTime {
    type Output = Self;

    fn add(self, by: SignedDuration) -> Self {
        Self(self.0 + by)
    }
}

impl Add<Duration> for GameTime {
    type Output = Self;

    fn add(self, by: Duration) -> Self {
        Self(self.0 + by)
    }
}

impl AddAssign<SignedDuration> for GameTime {
    fn add_assign(&mut self, by: SignedDuration) {
        self.0 += by;
    }
}

impl Sub<SignedDuration> for GameTime {
    type Output = Self;

    fn sub(self, by: SignedDuration) -> Self {
        Self(self.0 - by)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_times_keep_their_digits() {
        let second = GameTime::from_iso("2026-12-24T20:13:05").unwrap();
        for (nanos, digits) in [
            (0, ""),
            (120_000_000, ".120"),
            (7_000_000, ".007"),
            (123_456_000, ".123456"),
            (120_400_000, ".120400"),
            (1, ".000000001"),
        ] {
            let at = second + SignedDuration::from_nanos(nanos);
            let saved = serde_json::to_string(&at).unwrap();
            assert_eq!(saved, format!("\"2026-12-24T20:13:05{digits}\""));
            assert_eq!(at.to_string(), format!("2026-12-24 20:13:05{digits}"));
            assert_eq!(serde_json::from_str::<GameTime>(&saved).unwrap(), at);
        }
    }

    #[test]
    fn millis_count_from_1970() {
        assert_eq!(GameTime::default().millis(), 0);
        let at = GameTime::from_iso("2026-12-24T20:13:05").unwrap() + SignedDuration::from_millis(120);
        assert_eq!(at.millis(), 1_798_143_185_120);
        assert_eq!(GameTime::from_millis(at.millis()), Some(at));
        assert_eq!(GameTime::from_millis(i64::MAX), None);
    }
}
