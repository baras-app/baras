use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use baras_types::history::AreaSeen;
use chrono::NaiveDateTime;
use encoding_rs::WINDOWS_1252;
use memchr::{memchr, memmem, memrchr};
use serde::{Deserialize, Serialize};

use super::{CombatEvent, EntityKind, LogDate, LogError, LogParser, MAX_LINE_BYTES, line_time, lines, without_ending};
use crate::game_data::{effect_id, effect_type_id};
use crate::intern::resolve;

/// Raised when the same log gives other contents than before
const VERSION: u32 = 1;
const PIECE: usize = 1024 * 1024;
const HEAD: u64 = 16 * 1024;
const AREA_ENTERED: &[u8] = b"{836045448953664}";
const ENTER_COMBAT: &[u8] = b"{836045448945489}";

/// Whose log it is, where they were and until when. Only the few lines that say so are parsed
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogContents {
    /// None when the log has no area entry and no fight of theirs
    pub player: Option<LogOwner>,
    /// Its code, e.g. `he3000` (see `game_data::server_name`)
    pub server: Option<String>,
    pub first_line_at: Option<NaiveDateTime>,
    pub last_event_at: Option<NaiveDateTime>,
    /// Each area and difficulty once, in the order they were entered
    pub areas: Vec<AreaSeen>,
    /// Of the log when it was read
    pub size: u64,
    /// Where the last line without an ending starts: a log that grew is read on from there
    read_on_at: u64,
    version: u32,
}

/// The player who logged
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogOwner {
    pub id: i64,
    pub name: String,
}

impl LogContents {
    /// Of any log. Without a `date` its name has to have one
    pub fn of(path: &Path, date: Option<LogDate>) -> Result<Self, LogError> {
        Self::read_on(None, path, date)
    }

    pub fn from_reader(log: impl Read, date: LogDate) -> Result<Self, LogError> {
        let mut contents = Self::nothing();
        contents.add(log, date).map_err(LogError::Read)?;
        Ok(contents)
    }

    /// Found by an older version of the engine: read the log again
    pub fn is_outdated(&self) -> bool {
        self.version != VERSION
    }

    /// Reads only what was added since `known`, if the log still begins as it did
    pub(super) fn read_on(known: Option<&Self>, path: &Path, date: Option<LogDate>) -> Result<Self, LogError> {
        let name = path.file_name().map(|name| name.to_string_lossy());
        let date = LogDate::find(date, name.as_deref())?;
        let mut file = File::open(path).map_err(|e| LogError::Open(path.to_path_buf(), e))?;
        if let Some(known) = known.filter(|known| !known.is_outdated())
            && known.is_start_of(&mut file, date).map_err(LogError::Read)?
        {
            let mut contents = known.clone();
            contents.size = known.read_on_at;
            file.seek(SeekFrom::Start(known.read_on_at)).map_err(LogError::Read)?;
            contents.add(file, date).map_err(LogError::Read)?;
            return Ok(contents);
        }
        file.rewind().map_err(LogError::Read)?;
        Self::from_reader(file, date)
    }

    fn nothing() -> Self {
        Self {
            player: None,
            server: None,
            first_line_at: None,
            last_event_at: None,
            areas: Vec::new(),
            size: 0,
            read_on_at: 0,
            version: VERSION,
        }
    }

    fn is_start_of(&self, file: &mut File, date: LogDate) -> io::Result<bool> {
        if self.first_line_at.is_none() || file.metadata()?.len() < self.size {
            return Ok(false);
        }
        let mut head = Vec::new();
        file.take(HEAD).read_to_end(&mut head)?;
        Ok(first_line_at(&head, date) == self.first_line_at)
    }

    /// Piece by piece and not mapped: a log on a network drive or in the cloud can go away meanwhile
    fn add(&mut self, mut log: impl Read, date: LogDate) -> io::Result<()> {
        let mut piece = Vec::with_capacity(PIECE + MAX_LINE_BYTES);
        loop {
            let read = log.by_ref().take(PIECE as u64).read_to_end(&mut piece)?;
            if read == 0 {
                self.add_unfinished(&piece, date);
                return Ok(());
            }
            self.size += read as u64;
            match memrchr(b'\n', &piece) {
                Some(last) => {
                    let whole = last + 1;
                    self.add_lines(&piece[..whole], date);
                    self.read_on_at = self.size - (piece.len() - whole) as u64;
                    piece.drain(..whole);
                }
                // Too long to be a line of the game, and still too long like this
                None => piece.truncate(MAX_LINE_BYTES + 1),
            }
        }
    }

    /// The game may still be writing it, so only its time counts: an id can be cut off
    fn add_unfinished(&mut self, line: &[u8], date: LogDate) {
        if let Some(parser) = self.parser(line, date)
            && let Some(event) = parse(&parser, line)
        {
            self.last_event_at = Some(event.timestamp);
        }
    }

    /// None before the first line with a time
    fn parser(&mut self, log: &[u8], date: LogDate) -> Option<LogParser> {
        self.first_line_at = self.first_line_at.or_else(|| first_line_at(log, date));
        self.first_line_at.map(LogParser::resumed)
    }

    fn add_lines(&mut self, log: &[u8], date: LogDate) {
        let Some(parser) = self.parser(log, date) else {
            return;
        };
        let parse = |line: &[u8]| parse(&parser, line);

        for event in lines_with(log, AREA_ENTERED).filter_map(parse) {
            if event.effect.type_id == effect_type_id::AREAENTERED {
                self.enter_area(&event);
            }
        }
        // A log that goes on after a crash has no area entry. Discipline lines come for the whole group
        if self.player.is_none() {
            self.player = lines_with(log, ENTER_COMBAT)
                .filter_map(parse)
                .filter(|event| event.effect.effect_id == effect_id::ENTERCOMBAT)
                .find_map(|event| LogOwner::of(&event));
        }
        let last = log.rsplit(|b| *b == b'\n').find_map(parse);
        self.last_event_at = last.map(|event| event.timestamp).or(self.last_event_at);
    }

    fn enter_area(&mut self, event: &CombatEvent) {
        if self.player.is_none() {
            self.player = LogOwner::of(event);
        }
        let area = &event.effect;
        let server = resolve(area.server);
        if self.server.is_none() && !server.is_empty() {
            self.server = Some(server.to_owned());
        }
        let is_known = self
            .areas
            .iter()
            .any(|seen| seen.area_id == area.effect_id && seen.difficulty_id == area.difficulty_id);
        if area.effect_id != 0 && !is_known {
            self.areas.push(AreaSeen {
                area_id: area.effect_id,
                area_name: resolve(area.effect_name).to_owned(),
                difficulty_id: area.difficulty_id,
                difficulty: resolve(area.difficulty_name).to_owned(),
            });
        }
    }
}

impl LogOwner {
    /// Of a line only the player who logs gets
    fn of(event: &CombatEvent) -> Option<Self> {
        let source = &event.source_entity;
        (source.entity_type == EntityKind::Player && source.log_id != 0).then(|| Self {
            id: source.log_id,
            name: resolve(source.name).to_owned(),
        })
    }
}

fn parse(parser: &LogParser, line: &[u8]) -> Option<CombatEvent> {
    let (text, _, _) = WINDOWS_1252.decode(without_ending(line));
    parser.parse_line(0, &text)
}

fn first_line_at(log: &[u8], date: LogDate) -> Option<NaiveDateTime> {
    lines(log).find_map(line_time).map(|first| date.first_line_at(first))
}

fn lines_with<'a>(log: &'a [u8], marker: &'a [u8]) -> impl Iterator<Item = &'a [u8]> {
    memmem::find_iter(log, marker).map(move |hit| {
        let start = memrchr(b'\n', &log[..hit]).map_or(0, |at| at + 1);
        let end = memchr(b'\n', &log[hit..]).map_or(log.len(), |at| hit + at);
        &log[start..end]
    })
}
