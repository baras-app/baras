use serde::{Deserialize, Serialize};

/// What moving timer edits into preferences did
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimerMigrationReport {
    pub prefs_set: usize,
    pub copies_removed: usize,
    /// (custom file, boss id, timer id)
    pub pinned: Vec<(String, String, String)>,
    pub skipped_files: Vec<String>,
}

impl TimerMigrationReport {
    pub fn is_empty(&self) -> bool {
        self.prefs_set == 0 && self.copies_removed == 0 && self.pinned.is_empty() && self.skipped_files.is_empty()
    }
}
