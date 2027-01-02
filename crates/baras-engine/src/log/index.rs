use std::collections::HashMap;
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::game_time::GameTime;
use serde::{Deserialize, Serialize};

use super::{LogContents, LogError, game_log_started};
use crate::shown;

/// The game's logs in one folder. A plain value: whoever has it says where it is saved and when it is brought up to date.
///
/// Holds only names exactly as the game writes them. Programs archive and delete what is listed here, and a log the
/// player renamed to keep must not be among them.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LogIndex {
    /// By path, which in one folder is by time
    logs: Vec<LogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub path: PathBuf,
    /// By its name
    pub started_at: GameTime,
    /// When it was last looked at
    pub size: u64,
    /// From the last time it was read, which can be before it grew: see `current_contents`
    pub contents: Option<LogContents>,
    #[serde(skip)]
    modified: Option<SystemTime>,
    /// Size and time of a log that could not be read: not tried again before one of them changes
    #[serde(skip)]
    failed: Option<(u64, Option<SystemTime>)>,
    #[serde(skip)]
    in_cloud: bool,
}

impl LogIndex {
    /// Lists the folder and opens no log. What `known` has of a log stays with it
    pub fn list(folder: &Path, known: LogIndex) -> io::Result<Self> {
        let mut known: HashMap<PathBuf, LogEntry> = known.logs.into_iter().map(|log| (log.path.clone(), log)).collect();
        let mut logs = Vec::new();
        let (mut new, mut skipped) = (0, 0);
        for entry in std::fs::read_dir(folder)? {
            let Ok(entry) = entry else {
                skipped += 1;
                continue;
            };
            let path = entry.path();
            let Some(started_at) = game_log_started(&path) else {
                continue;
            };
            // Free on Windows, but 0 there for a log the game has just begun, and about the link for a link
            let listed = entry.metadata().ok().filter(|file| file.is_file() && file.len() > 0);
            let Some(file) = listed
                .or_else(|| std::fs::metadata(&path).ok())
                .filter(Metadata::is_file)
            else {
                skipped += 1;
                continue;
            };
            let mut log = known.remove(&path).unwrap_or_else(|| {
                new += 1;
                LogEntry::new(path, started_at)
            });
            log.found(&file);
            logs.push(log);
        }
        logs.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        tracing::info!(folder = %shown(folder), logs = logs.len(), new, skipped, "Listed the log folder");
        Ok(Self { logs })
    }

    /// Only the newest log, empty or not: by the names alone, so quick in any folder
    pub fn newest_in(folder: &Path) -> io::Result<Self> {
        let mut names: Vec<_> = std::fs::read_dir(folder)?
            .flatten()
            .filter_map(|entry| Some((game_log_started(&entry.path())?, entry.path())))
            .collect();
        names.sort_unstable();
        let newest = names.iter().rev().find_map(|(_, path)| LogEntry::at(path));
        Ok(Self {
            logs: newest.into_iter().collect(),
        })
    }

    /// Oldest first
    pub fn logs(&self) -> &[LogEntry] {
        &self.logs
    }

    /// Also one that is still empty
    pub fn newest(&self) -> Option<&LogEntry> {
        self.logs.iter().max_by_key(|log| log.started_at)
    }

    pub fn get(&self, path: &Path) -> Option<&LogEntry> {
        self.position(path).ok().map(|at| &self.logs[at])
    }

    /// Those with something new to read, newest first
    pub fn unread(&self) -> impl Iterator<Item = &LogEntry> {
        self.logs.iter().rev().filter(|log| log.needs_reading())
    }

    /// Reads all of them, one after the other. Returns those that could not be read
    pub fn read_unread(&mut self) -> Vec<(PathBuf, LogError)> {
        let unread = self.logs.iter_mut().rev().filter(|log| log.needs_reading());
        let results: Vec<_> = unread.map(|log| (log.read(), &log.path)).collect();
        if !results.is_empty() {
            let failed = results.iter().filter(|(read, _)| read.is_err()).count();
            tracing::info!(
                read = results.len() - failed,
                failed,
                "Read the logs that were new or had grown"
            );
        }
        let failed = results.into_iter();
        failed
            .filter_map(|(read, path)| Some((path.clone(), read.err()?)))
            .collect()
    }

    /// Whether it is new here. One that is not is looked at again
    pub fn add(&mut self, path: &Path) -> bool {
        match self.position(path) {
            Ok(at) => {
                self.logs[at].look();
                false
            }
            Err(at) => {
                let Some(log) = LogEntry::at(path) else {
                    return false;
                };
                self.logs.insert(at, log);
                true
            }
        }
    }

    pub fn put(&mut self, log: LogEntry) {
        match self.position(&log.path) {
            Ok(at) => self.logs[at] = log,
            Err(at) => self.logs.insert(at, log),
        }
    }

    /// After reading a copy elsewhere. One removed meanwhile does not come back
    pub fn update(&mut self, log: LogEntry) {
        if let Ok(at) = self.position(&log.path) {
            self.logs[at] = log;
        }
    }

    pub fn remove(&mut self, path: &Path) -> Option<LogEntry> {
        let at = self.position(path).ok()?;
        Some(self.logs.remove(at))
    }

    pub fn look_at(&mut self, path: &Path) {
        if let Ok(at) = self.position(path) {
            self.logs[at].look();
        }
    }

    pub fn look_at_all(&mut self) {
        self.logs.iter_mut().for_each(LogEntry::look);
    }

    fn position(&self, path: &Path) -> Result<usize, usize> {
        self.logs.binary_search_by(|log| log.path.as_path().cmp(path))
    }
}

impl LogEntry {
    /// None when there is no such file, or its name is not exactly the game's
    pub fn at(path: &Path) -> Option<Self> {
        let started_at = game_log_started(path)?;
        let file = std::fs::metadata(path).ok().filter(Metadata::is_file)?;
        let mut log = Self::new(path.to_path_buf(), started_at);
        log.found(&file);
        Some(log)
    }

    fn new(path: PathBuf, started_at: GameTime) -> Self {
        Self {
            path,
            started_at,
            size: 0,
            contents: None,
            modified: None,
            failed: None,
            in_cloud: false,
        }
    }

    fn found(&mut self, file: &Metadata) {
        self.size = file.len();
        self.modified = file.modified().ok();
        self.in_cloud = is_in_cloud(file);
    }

    pub fn file_name(&self) -> &str {
        self.path.file_name().and_then(|name| name.to_str()).unwrap_or_default()
    }

    /// The game makes a log before it has a line for it
    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    /// Only its name and size are on this Mac: reading it downloads it from iCloud
    pub fn is_in_cloud(&self) -> bool {
        self.in_cloud
    }

    /// Asks the disk for its size. Of a log that cannot be found the last one stays
    pub fn look(&mut self) {
        if let Ok(file) = std::fs::metadata(&self.path) {
            self.found(&file);
        }
    }

    /// None before it is read, and once it has more than was read
    pub fn current_contents(&self) -> Option<&LogContents> {
        self.contents
            .as_ref()
            .filter(|contents| contents.size == self.size && !contents.is_outdated())
    }

    pub fn needs_reading(&self) -> bool {
        !self.is_empty() && self.current_contents().is_none() && self.failed != Some((self.size, self.modified))
    }

    /// Of a log that grew only what is new
    pub fn read(&mut self) -> Result<(), LogError> {
        match LogContents::read_on(self.contents.as_ref(), &self.path, None) {
            Ok(contents) => {
                self.size = contents.size;
                self.contents = Some(contents);
                self.failed = None;
                Ok(())
            }
            Err(e) => {
                self.failed = Some((self.size, self.modified));
                Err(e)
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn is_in_cloud(file: &Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const SF_DATALESS: u32 = 0x4000_0000;
    file.st_flags() & SF_DATALESS != 0
}

#[cfg(not(target_os = "macos"))]
fn is_in_cloud(_: &Metadata) -> bool {
    false
}

impl AsRef<Path> for LogEntry {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
