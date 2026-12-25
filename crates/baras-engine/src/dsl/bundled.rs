//! The definitions built into the program, under made-up paths so they load the way files do

use std::path::{Path, PathBuf};

use super::loader::index_file;
use super::{AreaIndex, Problem};

// `BUNDLED_DEFINITIONS: &[(&str, &str)]`: path below definitions/, text
include!(concat!(env!("OUT_DIR"), "/bundled_definitions.rs"));

const ROOT: &str = "<bundled>";

pub(super) fn text(path: &Path) -> Option<&'static str> {
    let path = path.strip_prefix(ROOT).ok()?;
    BUNDLED_DEFINITIONS
        .iter()
        .find(|(name, _)| Path::new(name) == path)
        .map(|(_, text)| *text)
}

pub(crate) fn area_index() -> AreaIndex {
    let mut index = AreaIndex::new();
    let mut problems = Vec::new();
    for (name, _) in BUNDLED_DEFINITIONS {
        if name.starts_with("encounters/") && name.ends_with(".toml") {
            index_file(PathBuf::from(ROOT).join(name), &mut index, &mut problems);
        }
    }
    problems.iter().for_each(Problem::log);
    index
}

/// With their boss models, by their path below encounters/
pub(crate) fn encounter_files() -> impl Iterator<Item = (&'static str, &'static str)> {
    BUNDLED_DEFINITIONS
        .iter()
        .filter_map(|(name, text)| Some((name.strip_prefix("encounters/")?, *text)))
}

/// In file name order: the first definition of an id wins
pub(crate) fn effect_files() -> impl Iterator<Item = (&'static str, &'static str)> {
    BUNDLED_DEFINITIONS
        .iter()
        .copied()
        .filter(|(name, _)| name.starts_with("effects/"))
}
