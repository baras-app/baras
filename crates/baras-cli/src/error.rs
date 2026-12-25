use std::io;
use std::path::{Path, PathBuf};

use baras_engine::DefinitionsError;
use baras_engine::log::LogError;

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("could not read {}: {source}", .path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("could not write {}: {source}", .path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error("{} is not what this version's parse worker writes: {source}", .path.display())]
    NotFromWorker { path: PathBuf, source: serde_json::Error },
    #[error("no definitions folder at {}. Pass one with --definitions", .0.display())]
    NoDefinitions(PathBuf),
    #[error("no definitions in {}. Pass the folder that has encounters and effects with --definitions", .0.display())]
    EmptyDefinitions(PathBuf),
    #[error("{0} errors in the definitions")]
    BadDefinitions(usize),
    #[error(transparent)]
    Definitions(#[from] DefinitionsError),
    #[error("--date is for a single log: a folder holds logs from different days")]
    DateWithFolder,
    #[error("--date and --names are for --replay")]
    OnlyReplay,
    #[error("cues come from timers and effects: add encounters, effects or both to --with")]
    CuesAlone,
    #[error("could not find the game's log folder. Pass it with --log-dir")]
    NoGameFolder,
    #[error("{} was not written by baras-cli and would get mixed up with what it writes. Pass another folder with --out", .0.display())]
    NotOurs(PathBuf),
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
    Date(#[from] LogError),
}

fn date_message(error: &LogError) -> String {
    match error {
        LogError::NoDate { .. } => format!("{error}, with --date"),
        _ => error.to_string(),
    }
}

impl CliError {
    /// The command line asks for something that cannot be
    pub fn is_usage(&self) -> bool {
        matches!(self, Self::DateWithFolder | Self::OnlyReplay | Self::CuesAlone)
    }

    pub fn read(path: &Path) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_path_buf();
        move |source| Self::Read { path, source }
    }

    pub fn write(path: &Path) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_path_buf();
        move |source| Self::Write { path, source }
    }
}
