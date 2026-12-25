use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use baras_engine::atomic_write::write_atomic;
use baras_engine::log::{LogContents, LogIndex};
use serde::{Deserialize, Serialize};

use crate::library::ArchivedLog;

/// What BARAS remembers of every log, in `log_index.json`. All of it can be read from the logs again
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct KnownLogs {
    /// The game's folder
    pub folder: LogIndex,
    /// By the log's own name, so moving the archive changes nothing
    pub archived: HashMap<String, LogContents>,
    /// Not tried again before a restart
    #[serde(skip)]
    pub unreadable_archives: HashSet<String>,
}

fn path() -> Option<PathBuf> {
    crate::paths::data_dir().map(|dir| dir.join("log_index.json"))
}

impl KnownLogs {
    pub fn load() -> Self {
        let read = |path: PathBuf| {
            std::fs::read(&path)
                .inspect_err(|e| crate::paths::warn_unless_missing(&path, e))
                .ok()
        };
        let Some(json) = path().and_then(read) else {
            return Self::default();
        };
        serde_json::from_slice(&json).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "Log index not readable, the logs are read again");
            Self::default()
        })
    }

    pub fn save(&self) {
        let Some(path) = path() else { return };
        let saved = serde_json::to_vec(self)
            .map_err(std::io::Error::from)
            .and_then(|json| write_atomic(&path, &json));
        if let Err(e) = saved {
            tracing::warn!(error = %e, "Failed to save the log index");
        }
    }

    /// None when it was of another log by that name
    pub fn archived_contents(&self, archive: &ArchivedLog) -> Option<&LogContents> {
        self.archived.get(&archive.filename).filter(|contents| {
            !contents.is_outdated() && archive.original_size.is_none_or(|size| size == contents.size)
        })
    }

    /// Adds what was remembered to what was found since the start
    pub fn absorb(&mut self, remembered: Self) {
        for log in remembered.folder.logs() {
            if self.folder.get(&log.path).is_none_or(|found| found.contents.is_none()) {
                self.folder.put(log.clone());
            }
        }
        for (name, contents) in remembered.archived {
            self.archived.entry(name).or_insert(contents);
        }
    }
}
