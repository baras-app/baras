use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use super::load::{read_boss_config, refuse_dynamic_state};
use crate::dsl::{AreaType, Level, Problem};

#[derive(Debug, Clone)]
pub struct AreaIndexEntry {
    pub name: String,
    pub area_id: i64,
    pub file_path: PathBuf,
}

pub type AreaIndex = HashMap<i64, AreaIndexEntry>;

/// Training dummy definitions' key: dummies stand only in content without its own definitions
/// (fleet, strongholds, open world)
pub(crate) const ANY_AREA_ID: i64 = 0;

pub fn build_area_index(dir: &Path) -> Result<AreaIndex, String> {
    let (index, problems) = index_areas(dir)?;
    problems.iter().for_each(Problem::log);
    Ok(index)
}

/// As [`build_area_index`], with what went wrong instead of log lines
pub fn index_areas(dir: &Path) -> Result<(AreaIndex, Vec<Problem>), String> {
    let mut index = HashMap::new();
    let mut problems = Vec::new();
    for path in definition_files(dir)? {
        if !is_custom_file(&path) {
            index_file(path, &mut index, &mut problems);
        }
    }
    Ok((index, problems))
}

/// In path order, so the same file wins on every machine when two are for one area
pub(super) fn definition_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    if dir.exists() {
        toml_files(dir, &mut files).map_err(|e| format!("Failed to read directory {}: {e}", dir.display()))?;
    }
    Ok(files)
}

pub(in crate::dsl) fn is_custom_file(path: &Path) -> bool {
    path.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.ends_with("_custom"))
}

pub(in crate::dsl) fn index_file(path: PathBuf, index: &mut AreaIndex, problems: &mut Vec<Problem>) {
    let file = read_boss_config(&path).and_then(|config| {
        refuse_dynamic_state(&config.bosses).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok((config.area, config.bosses.is_empty()))
    });
    match file {
        Ok((Some(area), _)) if area.area_id != ANY_AREA_ID || area.area_type == AreaType::TrainingDummy => {
            if let Some(existing) = index.get(&area.area_id) {
                let message = format!(
                    "area_id {} is also in {}, which this file replaces",
                    area.area_id,
                    existing.file_path.display()
                );
                problems.push(Problem::of_file(&path, Level::Error, "duplicate-area", message));
            }
            index.insert(
                area.area_id,
                AreaIndexEntry {
                    name: area.name,
                    area_id: area.area_id,
                    file_path: path,
                },
            );
        }
        Ok((_, true)) => {}
        Ok(_) => {
            let message = "without an `[area]` that has an `area_id` this file is never used".to_string();
            problems.push(Problem::of_file(&path, Level::Warning, "no-area", message));
        }
        Err(e) => problems.push(Problem::of_file(&path, Level::Error, "unreadable", e)),
    }
}

pub(crate) fn toml_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut paths = std::fs::read_dir(dir)?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.sort();
    for path in paths {
        if path.is_dir() {
            toml_files(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "toml") {
            out.push(path);
        }
    }
    Ok(())
}
