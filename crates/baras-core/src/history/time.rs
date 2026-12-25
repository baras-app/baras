//! The history clock: summary timestamps are ISO 8601 local time without a
//! zone, stored as milliseconds that take the local time at face value.

use chrono::DateTime;

use baras_engine::GameTime;
use baras_engine::encounter::summary::FinishedFight;

pub fn start_ms_of(iso: &str) -> Option<i64> {
    GameTime::from_iso(iso).map(ms_of)
}

pub(crate) fn ms_of(at: GameTime) -> i64 {
    at.naive().and_utc().timestamp_millis()
}

/// Inverse of `ms_of`; 1970 for an out-of-range value
pub(crate) fn game_time(ms: i64) -> GameTime {
    GameTime::from_log(DateTime::from_timestamp_millis(ms).unwrap_or_default().naive_utc())
}

/// What the history and the user's notes, tags and links know a fight of a log by
pub fn start_ms(fight: &FinishedFight) -> i64 {
    ms_of(fight.started_at.whole_second())
}

/// Inverse of `start_ms_of`; empty for an out-of-range value
pub(crate) fn iso_of(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms)
        .map(|t| GameTime::from_log(t.naive_utc()).iso())
        .unwrap_or_default()
}

pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}
