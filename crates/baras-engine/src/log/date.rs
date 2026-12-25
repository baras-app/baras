use std::path::Path;
use std::str::FromStr;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, Timelike};

use super::{LogError, lines, map};
use crate::game_time::GameTime;
use crate::log::line_time;

/// A first line this far from the time in the file name is across midnight from it (the name's clock has been seen an
/// hour behind the lines).
const OTHER_DAY_LEAD_HOURS: i64 = 12;

const GAME_PREFIX: &str = "combat_";
/// `2026-12-24_20_13_05`
const STAMP_LEN: usize = 19;

/// When a log was started. Its lines carry the time of day only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogDate {
    Started(GameTime),
    /// The first line gives the time
    Day(NaiveDate),
}

impl LogDate {
    /// The date given, else the one in the name. Never the file's modified time.
    pub fn find(given: Option<Self>, name: Option<&str>) -> Result<Self, LogError> {
        given
            .or_else(|| name.and_then(Self::from_name))
            .ok_or_else(|| LogError::NoDate {
                name: name.map(str::to_owned),
            })
    }

    /// The game's stamp anywhere in the name, so copies and renames that keep it still work
    pub fn from_name(name: &str) -> Option<Self> {
        name.match_indices(GAME_PREFIX)
            .find_map(|(at, prefix)| stamp(&name[at + prefix.len()..]))
            .map(|(at, _)| Self::Started(at))
    }

    /// When the log's first line was written; None when no line has a time
    pub fn started_at(self, log: &[u8]) -> Option<GameTime> {
        lines(log).find_map(line_time).map(|first| self.first_line_at(first))
    }

    pub(crate) fn first_line_at(self, first: NaiveTime) -> GameTime {
        let day = match self {
            Self::Day(day) => day,
            Self::Started(started) => {
                let started = started.naive();
                let day = started.date();
                let lead = first.signed_duration_since(started.time()).num_hours();
                if lead >= OTHER_DAY_LEAD_HOURS {
                    day.pred_opt().unwrap_or(day)
                } else if lead <= -OTHER_DAY_LEAD_HOURS {
                    day.succ_opt().unwrap_or(day)
                } else {
                    day
                }
            }
        };
        GameTime::from_log(day.and_time(first))
    }
}

/// When the log was started, by `LogDate::find`. Only a day without a time reads the file.
pub fn log_started_at(path: &Path, given: Option<LogDate>) -> Result<GameTime, LogError> {
    let name = path.file_name().map(|name| name.to_string_lossy());
    match LogDate::find(given, name.as_deref())? {
        LogDate::Started(at) => Ok(at),
        day => day
            .started_at(&map(path)?)
            .ok_or_else(|| LogError::NotALog(path.to_path_buf())),
    }
}

impl From<GameTime> for LogDate {
    fn from(started: GameTime) -> Self {
        Self::Started(started)
    }
}

impl FromStr for LogDate {
    type Err = LogError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        // chrono reads `26-12-24` as the year 26
        let has_full_year = s
            .split_once('-')
            .is_some_and(|(year, _)| year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()));
        if !has_full_year {
            return Err(LogError::BadDate(s.to_owned()));
        }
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
        .map(|at| Self::Started(GameTime::from_log(at)))
        .ok_or_else(|| LogError::BadDate(s.to_owned()))
    }
}

/// The date in a name exactly as the game writes it
pub fn from_game_name(name: &str) -> Option<GameTime> {
    let text = name.strip_suffix(".txt").unwrap_or(name).strip_prefix(GAME_PREFIX)?;
    let (at, rest) = stamp(text)?;
    (rest.is_empty() && text.len() > STAMP_LEN).then_some(at)
}

/// `2026-12-24_20_13_05` with an optional `_123456`, and what follows it
fn stamp(text: &str) -> Option<(GameTime, &str)> {
    let at = NaiveDateTime::parse_from_str(text.get(..STAMP_LEN)?, "%Y-%m-%d_%H_%M_%S").ok()?;
    let rest = &text[STAMP_LEN..];
    let digits = rest
        .strip_prefix('_')
        .map_or(0, |fraction| fraction.bytes().take_while(u8::is_ascii_digit).count());
    if digits == 0 {
        return Some((GameTime::from_log(at), rest));
    }
    let nanos = rest[1..=digits]
        .bytes()
        .chain(std::iter::repeat(b'0'))
        .take(9)
        .fold(0, |nanos, b| nanos * 10 + u32::from(b - b'0'));
    Some((GameTime::from_log(at.with_nanosecond(nanos)?), &rest[digits + 1..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::Log;

    fn read(log: Log) -> Result<Vec<String>, LogError> {
        log.events()?
            .map(|event| event.map(|e| format!("{} {}", e.line_number, e.timestamp)))
            .collect()
    }

    #[test]
    fn a_log_is_dated_by_what_is_given_then_by_its_name() {
        // (name, given date, times of the lines, when each was written; none is an error)
        let cases: &[(&str, Option<&str>, &[&str], &[&str])] = &[
            (
                "combat_2026-12-12_18_45_08_123456.txt",
                None,
                &["18:45:35", "18:45:36"],
                &["2026-12-12 18:45:35", "2026-12-12 18:45:36"],
            ),
            (
                "raid combat_2026-02-01_23_55_14_479011 (1).txt",
                None,
                &["23:55:14", "00:03:00"],
                &["2026-02-01 23:55:14", "2026-02-02 00:03:00"],
            ),
            ("raid night.txt", None, &["20:00:00"], &[]),
            (
                "raid night.txt",
                Some("2026-12-24"),
                &["23:50:00", "00:10:00"],
                &["2026-12-24 23:50:00", "2026-12-25 00:10:00"],
            ),
            (
                "raid night.txt",
                Some("2026-12-24"),
                &["00:05:00"],
                &["2026-12-24 00:05:00"],
            ),
            // The first line is written before the file gets its name, or after
            (
                "combat_2026-12-13_00_00_05_000000.txt",
                None,
                &["23:59:58"],
                &["2026-12-12 23:59:58"],
            ),
            (
                "combat_2026-12-12_23_59_58_000000.txt",
                None,
                &["00:00:01"],
                &["2026-12-13 00:00:01"],
            ),
            // The name's clock an hour behind the lines
            (
                "combat_2026-12-12_23_02_04_000000.txt",
                None,
                &["00:02:20"],
                &["2026-12-13 00:02:20"],
            ),
            (
                "combat_2026-12-12_18_45_08_123456.txt",
                Some("2026-01-26T20:15:00"),
                &["20:15:00"],
                &["2026-01-26 20:15:00"],
            ),
        ];
        let folder = tempfile::tempdir().unwrap();
        for (name, given, times, written) in cases {
            let crlf = times
                .iter()
                .map(|time| format!("[{time}.000] [] [] [] []"))
                .collect::<Vec<_>>()
                .join("\r\n\r\n");
            let lf = crlf.replace('\r', "");
            let path = folder.path().join(name);
            std::fs::write(&path, &crlf).unwrap();
            let expected: Vec<_> = (1..).zip(*written).map(|(line, at)| format!("{line} {at}")).collect();
            for log in [
                Log::open(&path).unwrap(),
                Log::from_bytes(lf.clone()).named(*name),
                Log::from_reader(std::io::Cursor::new(lf)).named(*name),
            ] {
                let log = match given {
                    Some(date) => log.on_date(date.parse().unwrap()),
                    None => log,
                };
                match read(log) {
                    Ok(events) => assert_eq!(events, expected, "{name} {given:?}"),
                    Err(e) => assert!(
                        written.is_empty() && matches!(e, LogError::NoDate { .. }),
                        "{name} {given:?}: {e}"
                    ),
                }
            }
        }
        for refused in ["2026-12-24T20:13:05Z", "2026-12-24T20:13:05+01:00", "26-12-24", "today"] {
            assert!(refused.parse::<LogDate>().is_err(), "{refused}");
        }
    }
}
