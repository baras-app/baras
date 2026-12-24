use std::io;
use std::path::{Path, PathBuf};

use baras_core::engine::DefinitionsError;
use baras_core::output::LogDateError;

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("{0} is not available yet")]
    NotAvailable(&'static str),
    #[error("could not read {}: {source}", .path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("could not write {}: {source}", .path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error("{} is not what this version's parse worker writes: {source}", .path.display())]
    NotFromWorker { path: PathBuf, source: serde_json::Error },
    #[error("no definitions folder at {}. Pass one with --definitions", .0.display())]
    NoDefinitions(PathBuf),
    #[error("{0} errors in the definitions")]
    BadDefinitions(usize),
    #[error(transparent)]
    Definitions(#[from] DefinitionsError),
    #[error("--date is for a single log: a folder holds logs from different days")]
    DateWithFolder,
    #[error("--date and --names are for --replay")]
    OnlyReplay,
    #[error("no .txt logs in {}", .0.display())]
    NoLogs(PathBuf),
    #[error("{} is {size} bytes, over the --max-bytes of {max}", .path.display())]
    TooLarge { path: PathBuf, size: u64, max: u64 },
    #[error("{failed} of {total} logs failed")]
    LogsFailed { failed: usize, total: usize },
    #[error("no pull {pull} in {}. Pulls in it: {known}", .path.display())]
    NoPull { path: PathBuf, pull: u64, known: String },
    #[error("could not write the messages: {0}")]
    Messages(#[source] io::Error),
    #[error("{}", date_message(.0))]
    Date(#[from] LogDateError),
}

fn date_message(error: &LogDateError) -> String {
    match error {
        LogDateError::NoDate { .. } => format!("{error}, with --date"),
        _ => error.to_string(),
    }
}

impl CliError {
    pub fn read(path: &Path) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_path_buf();
        move |source| Self::Read { path, source }
    }

    pub fn write(path: &Path) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_path_buf();
        move |source| Self::Write { path, source }
    }
}
