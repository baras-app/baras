use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use baras_engine::log::{HiddenNames, HideNames, game_log_started, line_time, lines, named_players, without_ending};
use baras_engine::shown;
use clap::Args;

use crate::cut::write_new;
use crate::error::CliError;
use crate::stderr;

#[derive(Args)]
pub struct AnonymizeArgs {
    /// A combat log, or a folder of them with its subfolders
    path: PathBuf,
    /// Folder for the copies, which keep their file names
    #[arg(long, value_name = "FOLDER", required_unless_present = "check")]
    out: Option<PathBuf>,
    /// Write nothing, and fail if a log still names a player
    #[arg(long, conflicts_with = "out")]
    check: bool,
}

pub fn run(args: &AnonymizeArgs) -> Result<(), CliError> {
    let logs = logs_at(&args.path)?;
    match &args.out {
        Some(out) => copy(&logs, out),
        None => check(&logs),
    }
}

struct LogFile {
    path: PathBuf,
    /// Below the folder that was passed
    name: PathBuf,
}

fn copy(logs: &[LogFile], out: &Path) -> Result<(), CliError> {
    if out.is_file() {
        return Err(CliError::OutIsFile(out.to_path_buf()));
    }
    // Before the first is written
    if let Some(there) = logs.iter().map(|log| out.join(&log.name)).find(|copy| copy.exists()) {
        return Err(CliError::AlreadyThere(there));
    }
    let mut failed = 0;
    for log in logs {
        match copy_one(log, &out.join(&log.name)) {
            Ok(()) => {}
            Err(e) => {
                stderr::warning(format_args!("skipped {}: {e}", shown(&log.path)));
                failed += 1;
            }
        }
    }
    stderr::note(format_args!("wrote {} to {}", count(logs.len() - failed), shown(out)));
    all_read(failed, logs.len())
}

fn copy_one(log: &LogFile, copy: &Path) -> Result<(), CliError> {
    let bytes = read(&log.path)?;
    let hidden = HiddenNames::scan(&bytes, HideNames::Everyone).rewrite(&bytes);
    let folder = copy.parent().unwrap_or(copy);
    std::fs::create_dir_all(folder).map_err(CliError::write(folder))?;
    write_new(copy, &hidden).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => CliError::AlreadyThere(copy.to_path_buf()),
        _ => CliError::write(copy)(e),
    })?;
    if game_log_started(copy).is_none() {
        stderr::note(format_args!(
            "{} keeps its file name: look for a player in it yourself",
            shown(copy)
        ));
    }
    Ok(())
}

fn check(logs: &[LogFile]) -> Result<(), CliError> {
    let (mut failed, mut named) = (0, 0);
    for log in logs {
        match read(&log.path) {
            Ok(bytes) => {
                let mentions = named_players(&bytes).count();
                if mentions > 0 {
                    // Not who: this can run where anyone reads along
                    stderr::warning(format_args!("{} names players {mentions} times", shown(&log.path)));
                    named += 1;
                }
            }
            Err(e) => {
                stderr::warning(format_args!("skipped {}: {e}", shown(&log.path)));
                failed += 1;
            }
        }
    }
    if named > 0 {
        return Err(CliError::NamesPlayers(named));
    }
    all_read(failed, logs.len())?;
    stderr::note(format_args!("no players named in {}", count(logs.len())));
    Ok(())
}

fn all_read(failed: usize, total: usize) -> Result<(), CliError> {
    match failed {
        0 => Ok(()),
        _ => Err(CliError::LogsFailed { failed, total }),
    }
}

fn count(logs: usize) -> String {
    match logs {
        1 => "1 log".to_string(),
        _ => format!("{logs} logs"),
    }
}

/// Only what the game wrote: anything else in the file could name a player where nothing looks for one
fn read(path: &Path) -> Result<Vec<u8>, CliError> {
    let log = std::fs::read(path).map_err(CliError::read(path))?;
    match lines(&log).position(|line| !is_from_game(line)) {
        Some(at) => Err(CliError::NotFromGame { line: at + 1 }),
        None => Ok(log),
    }
}

fn is_from_game(line: &[u8]) -> bool {
    // The last one can be cut off in a crash
    let is_cut = without_ending(line).len() == line.len();
    line.starts_with(b"[") && (is_cut || line_time(line).is_some())
}

/// Without links: an unpacked upload could point anywhere
fn logs_at(path: &Path) -> Result<Vec<LogFile>, CliError> {
    if !path.is_dir() {
        let name = path.file_name().unwrap_or(path.as_os_str()).into();
        return Ok(vec![LogFile {
            path: path.to_path_buf(),
            name,
        }]);
    }
    let mut logs = Vec::new();
    add_logs(path, Path::new(""), &mut logs).map_err(CliError::read(path))?;
    if logs.is_empty() {
        return Err(CliError::NoLogs(path.to_path_buf()));
    }
    logs.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(logs)
}

fn add_logs(folder: &Path, below: &Path, logs: &mut Vec<LogFile>) -> io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let (path, name) = (entry.path(), below.join(entry.file_name()));
        let kind = entry.file_type()?;
        if kind.is_dir() {
            add_logs(&path, &name, logs)?;
        } else if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("txt")) {
            if kind.is_symlink() {
                stderr::warning(format_args!(
                    "skipped {}: it is a link. Pass it alone to read it",
                    shown(&path)
                ));
            } else if entry.metadata()?.len() > 0 {
                logs.push(LogFile { path, name });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = "[20:00:00.000] [@Vexa Tor#690129185314118|(1.00,2.00,3.00,4.00)|(100/100)] [=] [] \
                        [Event {836045448945472}: TargetCleared {836045448953669}]\r\n";

    fn args(path: &Path, out: Option<PathBuf>) -> AnonymizeArgs {
        AnonymizeArgs {
            path: path.to_path_buf(),
            check: out.is_none(),
            out,
        }
    }

    #[test]
    fn a_folder_is_copied_without_names() {
        let dir = tempfile::tempdir().unwrap();
        let (logs, out) = (dir.path().join("logs"), dir.path().join("out"));
        std::fs::create_dir_all(logs.join("raid")).unwrap();
        std::fs::write(logs.join("a.txt"), LINE).unwrap();
        std::fs::write(logs.join("raid/b.txt"), format!("{LINE}[20:0")).unwrap();
        std::fs::write(logs.join("empty.txt"), "").unwrap();
        assert!(matches!(run(&args(&logs, None)), Err(CliError::NamesPlayers(2))));

        run(&args(&logs, Some(out.clone()))).unwrap();
        run(&args(&out, None)).unwrap();
        let hidden = LINE.replace("Vexa Tor#690129185314118", "Player 1#1");
        assert_eq!(std::fs::read_to_string(out.join("a.txt")).unwrap(), hidden);
        let b = std::fs::read_to_string(out.join("raid/b.txt")).unwrap();
        assert_eq!(b, format!("{hidden}[20:0"));
        assert_eq!(std::fs::read_to_string(logs.join("a.txt")).unwrap(), LINE);
    }

    #[test]
    fn nothing_is_written_over() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.txt", "b.txt"] {
            std::fs::write(dir.path().join(name), LINE).unwrap();
        }
        let out = dir.path().join("out");
        std::fs::create_dir(&out).unwrap();
        std::fs::write(out.join("b.txt"), "mine").unwrap();
        let result = copy(&logs_at(dir.path()).unwrap()[..2], &out);
        assert!(matches!(result, Err(CliError::AlreadyThere(_))));
        assert!(!out.join("a.txt").exists());
        assert_eq!(std::fs::read_to_string(out.join("b.txt")).unwrap(), "mine");
        let same = run(&args(&dir.path().join("a.txt"), Some(dir.path().to_path_buf())));
        assert!(matches!(same, Err(CliError::AlreadyThere(_))));
    }

    #[test]
    fn other_text_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log.txt");
        for (text, at) in [
            ("Vexa pulled early".to_string(), 1),
            (format!("{LINE}Vexa [20:00:00.000] pulled early\n{LINE}"), 2),
            (format!("{LINE}[Vexa] pulled early\n"), 2),
        ] {
            std::fs::write(&path, text).unwrap();
            assert!(matches!(read(&path), Err(CliError::NotFromGame { line }) if line == at));
        }
    }
}
