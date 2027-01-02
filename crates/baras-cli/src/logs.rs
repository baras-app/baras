use baras_engine::shown;
use std::io::{self, Write};
use std::path::Path;

use baras_engine::log::LogIndex;

use crate::error::CliError;
use crate::output::FolderReport;
use crate::stderr;

pub fn run(folder: &Path, hide_names: bool) -> Result<(), CliError> {
    let mut index = LogIndex::list(folder, LogIndex::default()).map_err(CliError::read(folder))?;
    let failed = index.read_unread();
    for (log, e) in &failed {
        stderr::warning(format_args!("skipped {}: {e}", shown(log)));
    }
    let mut report = FolderReport::from(&index);
    if hide_names {
        report.hide_names();
    }
    let json = serde_json::to_string_pretty(&report)
        .map_err(io::Error::from)
        .map_err(CliError::Messages)?;
    writeln!(io::stdout(), "{json}").map_err(CliError::Messages)?;
    match failed.len() {
        0 => Ok(()),
        failed => Err(CliError::LogsFailed {
            failed,
            total: index.logs().len(),
        }),
    }
}
