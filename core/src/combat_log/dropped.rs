use std::path::Path;

/// Lines logged in full before only milestone counts are reported
const LOGGED_LINES: u64 = 5;
/// Logged line text is cut to this many chars
const MAX_LINE_CHARS: usize = 200;

/// Counts lines `LogParser::parse_line` rejected in one read of a log, so a
/// format change shows up in the app log instead of vanishing silently.
/// Blank lines are not counted.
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
            tracing::warn!(path = %path.display(), line_number, line = %text, "Unparsed combat log line");
        } else if 10u64.pow(self.count.ilog10()) == self.count {
            tracing::warn!(path = %path.display(), dropped = self.count, "Still dropping combat log lines");
        }
    }

    /// One summary line at the end of a full read
    pub fn report(&self, path: &Path) {
        if self.count > 0 {
            tracing::warn!(path = %path.display(), dropped = self.count, "Combat log lines failed to parse");
        }
    }
}
