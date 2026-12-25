use std::io;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum LogError {
    #[error("could not open {}: {}", .0.display(), .1)]
    Open(PathBuf, #[source] io::Error),
    #[error("could not read the log: {0}")]
    Read(#[source] io::Error),
    #[error(
        "no date for {}, and its lines only carry the time of day. Pass the day it was started, like 2026-12-24 or \
         2026-12-24T20:13:05",
        .name.as_deref().unwrap_or("the log")
    )]
    NoDate { name: Option<String> },
    #[error("{0:?} is not a date in the log's local time, like 2026-12-24 or 2026-12-24T20:13:05")]
    BadDate(String),
    #[error("a replay's speed has to be a number above 0, not {0}")]
    BadSpeed(f64),
    #[error("{} has no combat log lines", .0.display())]
    NotALog(PathBuf),
}
