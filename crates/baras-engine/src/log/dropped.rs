use crate::shown;
use std::path::Path;

const LOGGED_LINES: u64 = 5;
const MAX_LINE_CHARS: usize = 200;

/// Counts rejected lines so a format change shows up in the app log instead of vanishing silently.
#[derive(Debug, Default)]
pub struct DroppedLines {
    count: u64,
}

impl DroppedLines {
    pub fn record(&mut self, path: &Path, line_number: u64, line: &str) {
        let line = line.trim_end();
        if line.is_empty() {
            return;
        }
        self.count += 1;
        if self.count <= LOGGED_LINES {
            let text: String = line.chars().take(MAX_LINE_CHARS).collect();
            tracing::warn!(path = %shown(path), line_number, line = %text, "Unparsed combat log line");
        } else if 10u64.pow(self.count.ilog10()) == self.count {
            tracing::warn!(path = %shown(path), dropped = self.count, "Still dropping combat log lines");
        }
    }

    pub fn count(&self) -> u64 {
        self.count
    }

    pub fn report(&self, path: &Path) {
        if self.count > 0 {
            tracing::warn!(path = %shown(path), dropped = self.count, "Combat log lines failed to parse");
        }
    }
}
