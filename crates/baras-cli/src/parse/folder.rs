use std::fs;
use std::path::{Path, PathBuf};

use crate::error::CliError;

/// Says that the files in the folder are ours to delete
const MARKER: &str = ".baras-cli";
const MARKER_TEXT: &str = "Written by baras-cli. It deletes its files here when it writes to this folder again.\n";
const SUMMARY: &str = "summary.json";

/// Makes the folder ready for one log: what an earlier run wrote is deleted, the summary first, so that one is never
/// beside files it does not describe. Files with our names in a folder that is not ours are left alone and refused.
pub fn prepare(out: &Path) -> Result<(), CliError> {
    if out.is_file() {
        return Err(CliError::OutIsFile(out.to_path_buf()));
    }
    fs::create_dir_all(out).map_err(CliError::write(out))?;
    let mut old = files_with_our_names(out)?;
    old.sort_by_key(|path| path.file_name().is_none_or(|name| name != SUMMARY));

    let marker = out.join(MARKER);
    if !marker.is_file() {
        return match old.into_iter().next() {
            Some(file) => Err(CliError::NotOurs(file)),
            None => fs::write(&marker, MARKER_TEXT).map_err(CliError::write(&marker)),
        };
    }
    old.iter()
        .try_for_each(|path| fs::remove_file(path).map_err(CliError::write(path)))
}

/// After a failed run into a folder that was not there before: takes it away again when nothing was written to it
pub fn leave(out: &Path) {
    if files_with_our_names(out).is_ok_and(|files| files.is_empty()) {
        let _ = fs::remove_file(out.join(MARKER));
        // Refuses one with anything else in it
        let _ = fs::remove_dir(out);
    }
}

fn files_with_our_names(folder: &Path) -> Result<Vec<PathBuf>, CliError> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).map_err(CliError::read(folder))? {
        let entry = entry.map_err(CliError::read(folder))?;
        let path = entry.path();
        if entry.file_name().to_str().is_some_and(is_our_name) && !path.is_dir() {
            found.push(path);
        }
    }
    Ok(found)
}

/// `0004.parquet` and `0004.csv`, and those with a fixed name
fn is_our_name(name: &str) -> bool {
    let is_events_file = name
        .strip_suffix(".parquet")
        .or_else(|| name.strip_suffix(".csv"))
        .is_some_and(|number| number.len() >= 4 && number.bytes().all(|b| b.is_ascii_digit()));
    is_events_file || matches!(name, SUMMARY | "signals.ndjson" | "fights.csv" | "players.csv")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn only_files_of_an_earlier_run_are_deleted() {
        let folder = tempfile::tempdir().unwrap();
        let ours = [
            "0000.parquet",
            "0011.csv",
            "10000.parquet",
            "fights.csv",
            "players.csv",
            "signals.ndjson",
            "summary.json",
        ];
        let others = ["001.csv", "2026-raids.csv", "notes.txt", "raid.parquet"];
        let put = |out: &Path, names: &[&str]| names.iter().for_each(|name| fs::write(out.join(name), name).unwrap());

        let used = folder.path().join("used");
        prepare(&used).unwrap();
        put(&used, &ours);
        put(&used, &others);
        fs::create_dir(used.join("0001.csv")).unwrap();
        prepare(&used).unwrap();
        let mut left = vec![MARKER, "0001.csv"];
        left.extend(others);
        left.sort();
        assert_eq!(names(&used), left);

        for name in ours {
            let foreign = folder.path().join(format!("foreign {name}"));
            fs::create_dir(&foreign).unwrap();
            put(&foreign, &[name]);
            assert!(matches!(prepare(&foreign), Err(CliError::NotOurs(_))), "{name}");
            assert_eq!(names(&foreign), [name]);
        }
    }
}
