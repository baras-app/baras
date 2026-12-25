use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::ops::Deref;
use std::path::Path;

use memchr::memchr;
use memmap2::Mmap;

use super::LogError;
use crate::log::MAX_LINE_BYTES;

const READ_BUFFER: usize = 64 * 1024;
/// Of a line over the limit: still over it when `without_ending` takes a CR off
pub(super) const KEPT_BYTES: usize = MAX_LINE_BYTES + 2;

/// The lines that count, as they are in the file, ending included. Empty ones are skipped and have no line number.
pub fn lines(log: &[u8]) -> Lines<'_> {
    Lines { rest: log }
}

pub struct Lines<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Lines<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<Self::Item> {
        while !self.rest.is_empty() {
            let len = memchr(b'\n', self.rest).map_or(self.rest.len(), |at| at + 1);
            let (line, rest) = self.rest.split_at(len);
            self.rest = rest;
            if !without_ending(line).is_empty() {
                return Some(line);
            }
        }
        None
    }
}

/// LF, CRLF or none
pub fn without_ending(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// False at the end. Never holds more than `KEPT_BYTES`.
fn read_line(reader: &mut impl BufRead, line: &mut Vec<u8>) -> io::Result<bool> {
    line.clear();
    loop {
        let read = match reader.fill_buf() {
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if read.is_empty() {
            return Ok(!line.is_empty());
        }
        let end = memchr(b'\n', read).map(|at| at + 1);
        let used = end.unwrap_or(read.len());
        line.extend_from_slice(&read[..used.min(KEPT_BYTES - line.len())]);
        reader.consume(used);
        if end.is_some() {
            return Ok(true);
        }
    }
}

pub(crate) fn map(path: &Path) -> Result<Mmap, LogError> {
    if path.is_dir() {
        return Err(LogError::Open(path.to_path_buf(), io::ErrorKind::IsADirectory.into()));
    }
    File::open(path)
        // SAFETY: only read, and the game only appends to a log. One that another program shortens meanwhile kills the
        // process on Unix (SIGBUS)
        .and_then(|file| unsafe { Mmap::map(&file) })
        .map_err(|e| LogError::Open(path.to_path_buf(), e))
}

pub(super) enum Held {
    Mapped(Mmap),
    Bytes(Vec<u8>),
}

impl Deref for Held {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Mapped(map) => map,
            Self::Bytes(bytes) => bytes,
        }
    }
}

pub(super) enum Source {
    Held {
        log: Held,
        at: usize,
    },
    Reader {
        reader: BufReader<Box<dyn Read + Send>>,
        line: Vec<u8>,
    },
}

impl Source {
    pub fn held(log: Held) -> Self {
        Self::Held { log, at: 0 }
    }

    pub fn reader(reader: Box<dyn Read + Send>) -> Self {
        Self::Reader {
            reader: BufReader::with_capacity(READ_BUFFER, reader),
            line: Vec::new(),
        }
    }

    pub fn into_held(self) -> io::Result<Held> {
        match self {
            Self::Held { log, .. } => Ok(log),
            Self::Reader { mut reader, .. } => {
                let mut bytes = Vec::new();
                reader.read_to_end(&mut bytes)?;
                Ok(Held::Bytes(bytes))
            }
        }
    }

    /// Without its ending, and only the start of one over the limit
    pub fn next_line(&mut self) -> io::Result<Option<&[u8]>> {
        match self {
            Self::Held { log, at } => {
                let log: &[u8] = log;
                let mut lines = lines(&log[*at..]);
                let line = lines.next();
                *at = log.len() - lines.rest.len();
                Ok(line.map(without_ending).map(|line| &line[..line.len().min(KEPT_BYTES)]))
            }
            Self::Reader { reader, line } => {
                loop {
                    if !read_line(reader, line)? {
                        return Ok(None);
                    }
                    if !without_ending(line).is_empty() {
                        break;
                    }
                }
                Ok(Some(without_ending(line)))
            }
        }
    }
}
