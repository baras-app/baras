//! The history clock: summary timestamps are ISO 8601 local time without a
//! zone, stored as milliseconds that take the local time at face value.

use jiff::ZonedDateTime;

use baras_engine::GameTime;
use baras_engine::fight::summary::FinishedFight;

pub fn start_ms_of(iso: &str) -> Option<i64> {
    GameTime::from_iso(iso).map(ms_of)
}

pub(crate) fn ms_of(at: GameTime) -> i64 {
    at.millis()
}

/// Inverse of `ms_of`; 1970 for an out-of-range value
pub(crate) fn game_time(ms: i64) -> GameTime {
    GameTime::from_millis(ms).unwrap_or_default()
}

/// What the history and the user's notes, tags and links know a fight of a log by
pub fn start_ms(fight: &FinishedFight) -> i64 {
    ms_of(fight.started_at.whole_second())
}

/// Inverse of `start_ms_of`; empty for an out-of-range value
pub(crate) fn iso_of(ms: i64) -> String {
    GameTime::from_millis(ms).map(GameTime::iso).unwrap_or_default()
}

pub fn now_iso() -> String {
    GameTime::from_log(ZonedDateTime::now().datetime()).iso()
}
