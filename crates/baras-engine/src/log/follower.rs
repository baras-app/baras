use std::fs::{File, Metadata};
use std::io::{self, Read as _, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use encoding_rs::WINDOWS_1252;
use memchr::memrchr;
use serde::{Deserialize, Serialize};

use super::live_clock::later;
use super::source::KEPT_BYTES;
use super::{LiveClock, LogDate, LogError, map, without_ending};
use crate::game_time::GameTime;
use crate::log::{CombatEvent, LogParser, UnreadLines};

/// The first line to read and its number, from 1
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogPosition {
    pub byte: u64,
    pub line: u64,
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub event: CombatEvent,
    /// Where the line starts. `event` has its number
    pub byte: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// There was something new, with this many events in it, and there may be more
    Lines(usize),
    Idle,
    /// The file got shorter, or another one took its place: open it from the start, with a new `Engine`
    Replaced,
}

/// Reads a log while the game writes it. Never waits, and has no clock of its own: callers pass the `Instant`.
pub struct Follower {
    file: File,
    path: PathBuf,
    identity: (u64, u64),
    end_at_open: u64,
    age_at_open: Duration,
    /// Start of `partial`
    byte: u64,
    line: u64,
    /// Read, but its end is not written yet. Of one over the limit only the start
    partial: Vec<u8>,
    /// Bytes of that line read and not kept
    left_out: u64,
    parser: LogParser,
    dropped: UnreadLines,
    clock: Option<LiveClock>,
}

impl Follower {
    /// From the start, or from the line at `from`
    pub fn open(path: impl Into<PathBuf>, date: Option<LogDate>, from: Option<LogPosition>) -> Result<Self, LogError> {
        let path = path.into();
        let date = {
            let name = path.file_name().map(|name| name.to_string_lossy());
            LogDate::find(date, name.as_deref())?
        };
        let from = from.unwrap_or(LogPosition { byte: 0, line: 1 });
        let first_line_at = match from.byte {
            0 => None,
            _ => date.started_at(&map(&path)?),
        };
        let failed = |e| LogError::Open(path.clone(), e);
        let mut file = File::open(&path).map_err(failed)?;
        let found = file.metadata().map_err(failed)?;
        file.seek(SeekFrom::Start(from.byte)).map_err(failed)?;
        Ok(Self {
            file,
            identity: identity(&found),
            end_at_open: found.len(),
            age_at_open: found
                .modified()
                .ok()
                .and_then(|written| written.elapsed().ok())
                .unwrap_or_default(),
            byte: from.byte,
            line: from.line,
            partial: Vec::new(),
            left_out: 0,
            parser: match first_line_at {
                Some(at) => LogParser::resumed(at),
                None => LogParser::new(date),
            },
            dropped: UnreadLines::default(),
            clock: None,
            path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Lines so far that could not be read
    pub fn unread_lines(&self) -> u64 {
        self.dropped.count()
    }

    /// Bytes still to read of what was there when the log was opened
    pub fn behind(&self) -> u64 {
        self.end_at_open.saturating_sub(self.read_to())
    }

    fn read_to(&self) -> u64 {
        self.byte + self.partial.len() as u64 + self.left_out
    }

    /// Reads at most `max_bytes` more and puts the lines they complete into `out`, emptied first. After an error the
    /// next call goes on where this one stopped.
    pub fn read(&mut self, out: &mut Vec<LogLine>, max_bytes: usize) -> io::Result<Progress> {
        out.clear();
        let new = (&self.file).take(max_bytes as u64).read_to_end(&mut self.partial)?;
        let complete = memrchr(b'\n', &self.partial).map_or(0, |at| at + 1);
        if new == 0 && complete == 0 {
            return Ok(match self.is_replaced()? {
                true => Progress::Replaced,
                false => Progress::Idle,
            });
        }
        let mut read = std::mem::take(&mut self.partial);
        out.extend(
            read[..complete]
                .split_inclusive(|b| *b == b'\n')
                .filter_map(|raw| self.parse(raw)),
        );
        read.drain(..complete);
        self.left_out += read.len().saturating_sub(KEPT_BYTES) as u64;
        read.truncate(KEPT_BYTES);
        self.partial = read;
        Ok(Progress::Lines(out.len()))
    }

    /// The last line if it has no line ending, for a log nobody writes to any more
    pub fn unfinished_line(&mut self) -> Option<LogLine> {
        let raw = std::mem::take(&mut self.partial);
        self.parse(&raw)
    }

    fn parse(&mut self, raw: &[u8]) -> Option<LogLine> {
        let byte = self.byte;
        self.byte += raw.len() as u64 + std::mem::take(&mut self.left_out);
        let text = without_ending(raw);
        let text = &text[..text.len().min(KEPT_BYTES)];
        if text.is_empty() {
            return None;
        }
        let number = self.line;
        self.line += 1;
        self.parser.anchor_on(text);
        let (text, _, _) = WINDOWS_1252.decode(text);
        let event = self.parser.parse_line(number, &text);
        if event.is_none() {
            self.dropped.record(&self.path, number, &text);
        }
        event.map(|event| LogLine { event, byte })
    }

    fn is_replaced(&self) -> io::Result<bool> {
        let at_path = std::fs::metadata(&self.path);
        // Asked second: the same file cannot be shorter now than it just was at the path
        let ours = self.file.metadata()?.len();
        if ours < self.read_to() {
            return Ok(true);
        }
        // Without one at the path it was renamed or deleted, and what is open can still be read. Windows gives a file
        // recreated under the same name the old creation time, so the length has a say too
        Ok(at_path.is_ok_and(|at_path| identity(&at_path) != self.identity || at_path.len() > ours))
    }

    /// The game's time as this line is read at `at`, never before the line
    pub fn on_line(&mut self, event: &CombatEvent, at: Instant) -> GameTime {
        match &mut self.clock {
            Some(clock) => clock.line(event.timestamp, at),
            None => {
                let now = event.timestamp;
                self.clock = Some(LiveClock::new(now, at));
                now
            }
        }
    }

    /// None before the first line
    pub fn now(&self, at: Instant) -> Option<GameTime> {
        self.clock.map(|clock| clock.now(at))
    }

    /// For when the lines that were there at open are read by their own times: starts the clock at the last one.
    /// Returns when the log was opened in game time, for `Engine::caught_up`. That takes the age of the file, which can
    /// be far too high: Windows may not update the modified time while the game has the file open. So it never ends a
    /// fight, and the clock does not use it.
    pub fn caught_up(&mut self, last_line: GameTime, in_fight: bool, opened: Instant) -> GameTime {
        self.clock = Some(LiveClock::new(last_line, opened));
        match in_fight {
            true => last_line,
            false => later(last_line, self.age_at_open),
        }
    }
}

/// Device and inode
#[cfg(unix)]
fn identity(file: &Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (file.dev(), file.ino())
}

/// Creation time
#[cfg(windows)]
fn identity(file: &Metadata) -> (u64, u64) {
    use std::os::windows::fs::MetadataExt;
    (file.creation_time(), 0)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use crate::log::{Log, MAX_LINE_BYTES};

    fn read_all(log: &mut Follower) -> (Vec<(LogPosition, String)>, Progress) {
        let (mut found, mut lines) = (Vec::new(), Vec::new());
        loop {
            let read = log.read(&mut lines, 7).unwrap();
            found.extend(lines.drain(..).map(|line| {
                let position = LogPosition {
                    byte: line.byte,
                    line: line.event.line_number,
                };
                (position, line.event.timestamp.to_string())
            }));
            if !matches!(read, Progress::Lines(_)) {
                return (found, read);
            }
        }
    }

    #[test]
    fn every_line_is_read_once_and_whole_however_the_file_grows() {
        // (what the game writes, the lines that completes: number, start and time)
        let writes: &[(&str, &[(u64, u64, &str)])] = &[
            ("", &[]),
            ("[23:59:58.000] [] [] [] []", &[]),
            ("\r", &[]),
            ("\n[23:59:59.000] [] [", &[(1, 0, "2026-12-24 23:59:58")]),
            ("] [] []\n", &[(2, 28, "2026-12-24 23:59:59")]),
            ("\r\n\n", &[]),
            ("not a line\r\n", &[]),
            (
                "[00:00:01.000] [] [] [] []\r\n[00:00:02.000] [] [] [] []\n[00:00:03.000]",
                &[(4, 70, "2026-12-25 00:00:01"), (5, 98, "2026-12-25 00:00:02")],
            ),
        ];
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("combat_2026-12-24_23_59_58_000000.txt");
        let mut game = File::create(&path).unwrap();
        let mut log = Follower::open(&path, None, None).unwrap();
        let mut all = Vec::new();
        for (written, completes) in writes {
            game.write_all(written.as_bytes()).unwrap();
            let expected: Vec<_> = completes
                .iter()
                .map(|&(line, byte, at)| (LogPosition { byte, line }, at.to_owned()))
                .collect();
            assert_eq!(read_all(&mut log), (expected.clone(), Progress::Idle), "{written:?}");
            all.extend(expected);
        }

        for (nth, (position, _)) in all.iter().enumerate() {
            let mut resumed = Follower::open(&path, None, Some(*position)).unwrap();
            assert_eq!(read_all(&mut resumed).0, all[nth..], "from {position:?}");
        }

        game.set_len(40).unwrap();
        assert_eq!(read_all(&mut log), (Vec::new(), Progress::Replaced), "shortened");

        let mut log = Follower::open(&path, None, None).unwrap();
        assert_eq!(read_all(&mut log).1, Progress::Idle);
        let other = folder.path().join("other.txt");
        std::fs::write(&other, "[20:00:00.000] [] [] [] []\r\n".repeat(3)).unwrap();
        std::fs::rename(&other, &path).unwrap();
        assert_eq!(read_all(&mut log), (Vec::new(), Progress::Replaced), "another file");
    }

    #[test]
    fn a_line_over_the_limit_is_counted_and_refused_however_it_is_read() {
        let good = "[20:00:00.000] [] [] [] []\r\n";
        let long = format!("[20:00:01.000] [] [] [] [] {}\r\n", "x".repeat(3 * MAX_LINE_BYTES));
        let named = format!(
            "[20:00:02.000] [{} {{1}}:2|(1.00,2.00,3.00,4.00)|(5/5)] [] [] []\r\n",
            "n".repeat(300)
        );
        let text = [good, &long, &named, good].concat();
        let date: LogDate = "2026-12-24".parse().unwrap();

        for log in [
            Log::from_bytes(text.clone()),
            Log::from_reader(std::io::Cursor::new(text.clone())),
        ] {
            let mut events = log.on_date(date).events().unwrap();
            let numbers: Vec<u64> = events.by_ref().map(|event| event.unwrap().line_number).collect();
            assert_eq!((numbers, events.unread_lines()), (vec![1, 4], 2));
        }

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("log.txt");
        std::fs::write(&path, &text).unwrap();
        let mut log = Follower::open(&path, Some(date), None).unwrap();
        let positions: Vec<_> = read_all(&mut log).0.into_iter().map(|(position, _)| position).collect();
        let last = (text.len() - good.len()) as u64;
        assert_eq!(
            positions,
            [LogPosition { byte: 0, line: 1 }, LogPosition { byte: last, line: 4 }]
        );
        assert_eq!(log.read_to(), text.len() as u64);
    }
}
