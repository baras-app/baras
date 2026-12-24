use std::path::PathBuf;

use encoding_rs::WINDOWS_1252;

use super::LogError;
use super::source::Source;
use crate::combat_log::{CombatEvent, DroppedLines, LogParser};

/// A log's events in order. Ends after a read error.
pub struct Events {
    source: Source,
    parser: LogParser,
    /// For warnings
    name: PathBuf,
    line_number: u64,
    dropped: u64,
    /// None when names are hidden: a warning shows the line
    warnings: Option<DroppedLines>,
    ended: bool,
}

impl Events {
    pub(super) fn new(source: Source, parser: LogParser, name: Option<String>, names_hidden: bool) -> Self {
        Self {
            source,
            parser,
            name: name.unwrap_or_default().into(),
            line_number: 0,
            dropped: 0,
            warnings: (!names_hidden).then(DroppedLines::default),
            ended: false,
        }
    }

    /// Lines so far that could not be read
    pub fn dropped(&self) -> u64 {
        self.dropped
    }
}

impl Iterator for Events {
    type Item = Result<CombatEvent, LogError>;

    fn next(&mut self) -> Option<Self::Item> {
        while !self.ended {
            let line = match self.source.next_line() {
                Ok(Some(line)) => line,
                Ok(None) => {
                    self.ended = true;
                    if let Some(warnings) = &self.warnings {
                        warnings.report(&self.name);
                    }
                    return None;
                }
                Err(e) => {
                    self.ended = true;
                    return Some(Err(LogError::Read(e)));
                }
            };
            self.line_number += 1;
            self.parser.anchor_on(line);
            let (text, _, _) = WINDOWS_1252.decode(line);
            if let Some(event) = self.parser.parse_line(self.line_number, &text) {
                return Some(Ok(event));
            }
            self.dropped += 1;
            if let Some(warnings) = &mut self.warnings {
                warnings.record(&self.name, self.line_number, &text);
            }
        }
        None
    }
}
