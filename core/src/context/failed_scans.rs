//! Logs the area indexer could not read, so it doesn't retry them on every run.
//! Kept in memory only: a restart retries everything, and so does any change
//! to a log's size or mtime (an offline cloud file that finished downloading).

use hashbrown::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct FailedScans(HashMap<PathBuf, (u64, u64)>);

impl FailedScans {
    pub fn record(&mut self, path: &Path, len: u64, mtime_secs: u64) {
        self.0.insert(path.to_path_buf(), (len, mtime_secs));
    }

    pub fn clear(&mut self, path: &Path) {
        self.0.remove(path);
    }

    /// True when `path` failed before and hasn't changed since
    pub fn should_skip(&self, path: &Path, len: u64, mtime_secs: u64) -> bool {
        self.0.get(path) == Some(&(len, mtime_secs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_scan_skipped_until_size_or_mtime_changes() {
        let mut failed = FailedScans::default();
        let p = Path::new("/logs/a.txt");
        failed.record(p, 100, 5);
        assert!(failed.should_skip(p, 100, 5));
        assert!(!failed.should_skip(p, 101, 5), "grew: retry");
        assert!(!failed.should_skip(p, 100, 6), "touched: retry");
        assert!(!failed.should_skip(Path::new("/logs/b.txt"), 100, 5));
    }

    #[test]
    fn cleared_scan_not_skipped() {
        let mut failed = FailedScans::default();
        let p = Path::new("/logs/a.txt");
        failed.record(p, 100, 5);
        failed.clear(p);
        assert!(!failed.should_skip(p, 100, 5));
    }
}
