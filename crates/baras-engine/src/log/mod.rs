mod combat_event;
mod contents;
pub(crate) mod date;
mod error;
mod event_kind;
mod events;
mod folder;
mod follower;
mod index;
mod live_clock;
mod newest;
mod parser;
mod source;
mod unread;

use std::io;
use std::path::PathBuf;

pub use combat_event::*;
pub use contents::{LogContents, LogOwner};
pub use date::{LogDate, log_started_at};
pub use error::LogError;
pub use event_kind::event_kind;
pub use events::Events;
pub use folder::{default_folder, newer_folder};
pub use follower::{Follower, LogLine, LogPosition, Progress};
pub use index::{LogEntry, LogIndex};
pub use live_clock::LiveClock;
pub use newest::{comes_right_after, game_log_started};
pub use parser::{HiddenNames, HideNames, LogParser, line_time, named_players, player_ids};
pub use source::{Lines, lines, without_ending};
pub use unread::UnreadLines;

pub(crate) use date::from_game_name;
pub(crate) use newest::newest_log;
pub(crate) use parser::MAX_LINE_BYTES;
pub(crate) use source::map;
use source::{Held, Source};

/// A finished log, wherever it comes from
pub struct Log {
    source: Source,
    name: Option<String>,
    date: Option<LogDate>,
    hide: Option<HideNames>,
}

impl Log {
    /// Does not need a date yet: `events` does
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, LogError> {
        let path = path.into();
        let mut log = Self::new(Source::held(Held::Mapped(map(&path)?)));
        log.name = path.file_name().map(|name| name.to_string_lossy().into_owned());
        Ok(log)
    }

    pub fn from_bytes(bytes: impl Into<Vec<u8>>) -> Self {
        Self::new(Source::held(Held::Bytes(bytes.into())))
    }

    /// Read once and never held whole, unless names are hidden
    pub fn from_reader(reader: impl io::Read + Send + 'static) -> Self {
        Self::new(Source::reader(Box::new(reader)))
    }

    fn new(source: Source) -> Self {
        Self {
            source,
            name: None,
            date: None,
            hide: None,
        }
    }

    /// The file name, for its date: uploads often still have the original one
    pub fn named(self, name: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            ..self
        }
    }

    pub fn on_date(self, date: LogDate) -> Self {
        Self {
            date: Some(date),
            ..self
        }
    }

    pub fn hide_names(self, hide: HideNames) -> Self {
        Self {
            hide: Some(hide),
            ..self
        }
    }

    pub fn events(self) -> Result<Events, LogError> {
        let date = LogDate::find(self.date, self.name.as_deref())?;
        let mut parser = LogParser::new(date);
        let mut source = self.source;
        if let Some(hide) = self.hide {
            // Who logged, and so who is hidden, can come after the first mention of a player
            let log = source.into_held().map_err(LogError::Read)?;
            parser = parser.with_hidden_names(HiddenNames::scan(&log, hide));
            source = Source::held(log);
        }
        Ok(Events::new(source, parser, self.name, self.hide.is_some()))
    }
}
