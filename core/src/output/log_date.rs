use std::io::Read;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};

/// `2026-01-26_20_00_00_123456`
const STAMP_LEN: usize = 26;

/// When a log was started, as given by the caller
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogDate {
    Day(NaiveDate),
    Time(NaiveDateTime),
}

#[derive(Debug, thiserror::Error)]
pub enum LogDateError {
    #[error(
        "{} does not say when it was recorded, and its lines only carry the time of day. Pass the day it was started, \
         e.g. --date 2026-01-26",
        .0.display()
    )]
    Missing(PathBuf),
    #[error("{} does not start with a combat log line", .0.display())]
    NotALog(PathBuf),
    #[error("could not read {}: {source}", .path.display())]
    Read { path: PathBuf, source: std::io::Error },
}

impl FromStr for LogDate {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if let Ok(day) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
            return Ok(Self::Day(day));
        }
        [
            "%Y-%m-%dT%H:%M:%S%.f",
            "%Y-%m-%d %H:%M:%S%.f",
            "%Y-%m-%dT%H:%M",
            "%Y-%m-%d %H:%M",
        ]
        .iter()
        .find_map(|format| NaiveDateTime::parse_from_str(s, format).ok())
        .map(Self::Time)
        .ok_or_else(|| "expected a date like 2026-01-26 or 2026-01-26T20:15:00".to_string())
    }
}

/// The date a log starts on: the one given, else the game's own stamp anywhere in the file name, so copies and
/// renames that keep it still work. Never the file's modified time.
pub fn log_started_at(path: &Path, given: Option<LogDate>) -> Result<NaiveDateTime, LogDateError> {
    match given {
        Some(LogDate::Time(time)) => Ok(time),
        Some(LogDate::Day(day)) => Ok(day.and_time(first_line_time(path)?)),
        None => path
            .file_name()
            .and_then(|name| stamp_in(&name.to_string_lossy()))
            .ok_or_else(|| LogDateError::Missing(path.to_path_buf())),
    }
}

fn stamp_in(name: &str) -> Option<NaiveDateTime> {
    name.match_indices("combat_").find_map(|(at, prefix)| {
        let start = at + prefix.len();
        NaiveDateTime::parse_from_str(name.get(start..start + STAMP_LEN)?, "%Y-%m-%d_%H_%M_%S_%6f").ok()
    })
}

fn first_line_time(path: &Path) -> Result<NaiveTime, LogDateError> {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(14).read_to_end(&mut head))
        .map_err(|source| LogDateError::Read {
            path: path.to_path_buf(),
            source,
        })?;
    std::str::from_utf8(&head)
        .ok()
        .and_then(|head| NaiveTime::parse_from_str(head, "[%H:%M:%S%.3f]").ok())
        .ok_or_else(|| LogDateError::NotALog(path.to_path_buf()))
}
