use std::io;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;

use super::from_game_name;

/// Only for a name exactly as the game writes it: a copy keeps the date of its original, but nothing is added to it
pub(crate) fn game_log_started(path: &Path) -> Option<NaiveDateTime> {
    path.file_name()?.to_str().and_then(from_game_name)
}

pub(crate) struct NewestLog {
    pub path: PathBuf,
    /// Another one started after `after` has lines too
    pub skips_one: bool,
}

/// The game's newest log started after `after`. The game creates a log before it has a line for it: one that is still
/// empty is left out.
pub(crate) fn newest_log(dir: &Path, after: Option<NaiveDateTime>) -> io::Result<Option<NewestLog>> {
    let mut logs = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if let Some(started) = game_log_started(&path)
            && after.is_none_or(|after| started > after)
        {
            logs.push((started, path));
        }
    }
    logs.sort_unstable();
    let mut with_lines = logs
        .into_iter()
        .rev()
        .map(|(_, path)| path)
        .filter(|path| std::fs::metadata(path).is_ok_and(|found| found.len() > 0));
    Ok(with_lines.next().map(|path| NewestLog {
        path,
        skips_one: with_lines.next().is_some(),
    }))
}
