//! The history clock: summary timestamps are ISO 8601 local time without a
//! zone, stored as milliseconds that take the local time at face value.

use chrono::NaiveDateTime;

use baras_engine::encounter::summary::FinishedFight;

pub(crate) const ISO: &str = "%Y-%m-%dT%H:%M:%S";

pub fn start_ms_of(iso: &str) -> Option<i64> {
    NaiveDateTime::parse_from_str(iso, ISO)
        .ok()
        .map(|t| t.and_utc().timestamp_millis())
}

/// What the history and the user's notes, tags and links know a fight of a log by
pub fn start_ms(fight: &FinishedFight) -> i64 {
    let start = fight.started_at.whole_second().naive();
    start.and_utc().timestamp_millis()
}

/// Inverse of `start_ms_of`; empty for an out-of-range value
pub(crate) fn iso_of(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|t| t.naive_utc().format(ISO).to_string())
        .unwrap_or_default()
}

pub(crate) fn iso_of_naive(t: NaiveDateTime) -> String {
    t.format(ISO).to_string()
}

pub fn now_iso() -> String {
    iso_of_naive(chrono::Local::now().naive_local())
}
