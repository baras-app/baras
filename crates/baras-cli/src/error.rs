use baras_engine::shown;
use std::io;
use std::path::{Path, PathBuf};

use baras_engine::DefinitionsError;
use baras_engine::log::LogError;

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("could not read {}: {source}", shown(.path))]
    Read { path: PathBuf, source: io::Error },
    #[error("could not write {}: {source}", shown(.path))]
    Write { path: PathBuf, source: io::Error },
    #[error("{} is not what this version's parse worker writes: {source}", shown(.path))]
    NotFromWorker { path: PathBuf, source: serde_json::Error },
    #[error("no definitions folder at {}. Pass one with --definitions", shown(.0))]
    NoDefinitions(PathBuf),
    #[error("no folder at {}. Pass the one with your own definitions with --user-definitions", shown(.0))]
    NoUserDefinitions(PathBuf),
    #[error("no definition files in {}. They end in .toml", shown(.0))]
    NothingToCheck(PathBuf),
    #[error("no definitions in {}. Pass the folder that has encounters and effects with --definitions", shown(.0))]
    EmptyDefinitions(PathBuf),
    #[error("mistakes in the definitions: {0}")]
    BadDefinitions(usize),
    #[error(transparent)]
    Definitions(#[from] DefinitionsError),
    #[error(transparent)]
    Talents(#[from] baras_engine::talents::TalentPicksError),
    #[error("--date is for a single log: a folder holds logs from different days")]
    DateWithFolder,
    #[error("--date and --names are for --replay")]
    OnlyReplay,
    #[error("cues come from timers and effects: add encounters, effects or both to --with")]
    CuesAlone,
    #[error("could not find the game's log folder. Pass it with --log-dir")]
    NoGameFolder,
    #[error("{} was not written by baras-cli and would get mixed up with what it writes. Pass another folder with --out", shown(.0))]
    NotOurs(PathBuf),
    #[error("{} is a file: --out has to be a folder", shown(.0))]
    OutIsFile(PathBuf),
    #[error("{} is already there, and is never written over. Pass another one with --out", shown(.0))]
    AlreadyThere(PathBuf),
    #[error("line {line} was not written by the game, so a player's name in it would be missed")]
    NotFromGame { line: usize },
    #[error("logs that still name players: {0}. Copy them without names with --out")]
    NamesPlayers(usize),
    #[error("no .txt logs in {}", shown(.0))]
    NoLogs(PathBuf),
    #[error("{} is {size} bytes, over the --max-bytes of {max}", shown(.path))]
    TooLarge { path: PathBuf, size: u64, max: u64 },
    #[error("{failed} of {total} logs failed")]
    LogsFailed { failed: usize, total: usize },
    #[error("no fight {fight} in {}. Fights in it: {known}", shown(.path))]
    NoFight { path: PathBuf, fight: u64, known: String },
    #[error("fight {fight} has no boss timers: {why}")]
    NoTimers { fight: u64, why: &'static str },
    #[error("could not listen on port {port}: {source}")]
    Port { port: u16, source: io::Error },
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
