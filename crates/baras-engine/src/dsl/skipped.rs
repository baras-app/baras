use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::loader::{AreaIndex, find_custom_file, is_custom_file, load_bosses_from_file, toml_files};
use super::{Level, Problem};

/// The app once moved edits of the old boss timers into these; nobody has to be told about them
fn is_retired_copy(path: &Path) -> bool {
    path.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.ends_with(".legacy_custom"))
}

/// The `_custom` files in `dir` that change nothing. They are read when their area is entered, too late to say so
/// then. `is_merged`: whether `dir` is the one whose edits are merged at all.
pub(crate) fn skipped_overlays(index: &AreaIndex, dir: &Path, is_merged: bool) -> Vec<Problem> {
    let mut files = Vec::new();
    if let Err(e) = toml_files(dir, &mut files) {
        return vec![Problem::of_file(dir, Level::Error, "unreadable", e.to_string())];
    }
    let used: HashSet<PathBuf> = index
        .values()
        .filter(|entry| is_merged && !entry.file_path.starts_with(dir))
        .filter_map(|entry| find_custom_file(&entry.file_path, dir))
        .collect();
    let problem = |path: PathBuf| {
        let (code, message) = match used.contains(&path) {
            true => ("unreadable", load_bosses_from_file(&path).err()?),
            false => ("not-used", "its edits are merged into no definition file".to_string()),
        };
        Some(Problem::of_file(&path, Level::Error, code, message))
    };
    files
        .into_iter()
        .filter(|path| is_custom_file(path) && !is_retired_copy(path))
        .filter_map(problem)
        .collect()
}
