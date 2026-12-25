use std::io;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;

use super::{LogDate, from_game_name};

/// Only for a name exactly as the game writes it: a copy keeps the date of its original, but nothing is added to it, and
/// it is the player's own
pub fn game_log_started(path: &Path) -> Option<NaiveDateTime> {
    let name = path.file_name()?.to_str()?;
    from_game_name(name).filter(|_| name.ends_with(".txt"))
}

/// Whether the game wrote no log with lines between the one named `previous` and `log`, in `log`'s folder. After a crash
/// it goes on in a new log without saying where the player is: only a log that comes right before can tell
/// (`AreaResume`)
pub fn comes_right_after(log: &Path, previous: &str) -> bool {
    let name = log.file_name().map(|name| name.to_string_lossy());
    let started = |name: &str| match LogDate::from_name(name) {
        Some(LogDate::Started(at)) => Some(at),
        _ => None,
    };
    let (Some(from), Some(to), Some(folder)) = (started(previous), name.as_deref().and_then(started), log.parent())
    else {
        return false;
    };
    let is_between = |path: &Path| {
        game_log_started(path).is_some_and(|at| from < at && at < to)
            && std::fs::metadata(path).is_ok_and(|found| found.len() > 0)
    };
    from < to && std::fs::read_dir(folder).is_ok_and(|logs| !logs.flatten().any(|log| is_between(&log.path())))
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
