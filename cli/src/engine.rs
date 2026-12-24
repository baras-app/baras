use std::num::NonZeroUsize;
use std::path::Path;

use baras_core::output::{LogArea, LogPlayer, SignalMessage};
use baras_core::{EncounterSummary, HideNames};
use chrono::NaiveDateTime;

use crate::definitions::Definitions;
use crate::error::CliError;

pub struct LogJob<'a> {
    pub path: &'a Path,
    pub started_at: NaiveDateTime,
    pub definitions: &'a Definitions,
    /// Where each pull's Parquet file goes; None writes none
    pub events_to: Option<&'a Path>,
    pub signals: bool,
    pub names: Option<HideNames>,
    pub threads: Option<NonZeroUsize>,
}

pub struct ParsedLog {
    pub player: Option<LogPlayer>,
    pub area: Option<LogArea>,
    pub unparsed_lines: u64,
    pub pulls: Vec<ParsedPull>,
    /// From `PullAttribution`
    pub signals: Vec<SignalMessage>,
}

pub struct ParsedPull {
    pub summary: EncounterSummary,
    pub parquet_file: Option<String>,
}

/// Waits for the engine's own event loop. A fight still open where the log stops is closed, and only real pulls get a
/// Parquet file.
pub fn parse_log(_job: &LogJob) -> Result<ParsedLog, CliError> {
    Err(CliError::NotAvailable("parsing logs"))
}
