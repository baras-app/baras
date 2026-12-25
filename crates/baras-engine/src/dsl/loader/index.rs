use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use toml::de::ValueDeserializer;

use super::load::read_definition;
use crate::dsl::rules::Source;
use crate::dsl::version::refuse_newer;
use crate::dsl::{AreaConfig, AreaType, DslError, Level, Problem};

/// The files of one area, lowest first: each lays its changes on top of the ones before it
#[derive(Debug, Clone)]
pub struct AreaIndexEntry {
    pub name: String,
    pub area_id: i64,
    /// The definitions as they come. Empty for an area only the player has
    pub files: Vec<PathBuf>,
    /// The player's own, on top
    pub edits: Vec<PathBuf>,
}

impl AreaIndexEntry {
    pub fn all_files(&self) -> impl Iterator<Item = &PathBuf> {
        self.files.iter().chain(&self.edits)
    }

    /// The first of its files, which stands for the area
    pub fn path(&self) -> &Path {
        self.all_files().next().map_or(Path::new(""), PathBuf::as_path)
    }
}

pub type AreaIndex = HashMap<i64, AreaIndexEntry>;

/// Training dummy definitions' key: dummies stand only in content without its own definitions
/// (fleet, strongholds, open world)
pub(crate) const ANY_AREA_ID: i64 = 0;

/// The areas of the definitions in `dir`, with the player's `own` on top. A folder that is not there has none
pub fn build_area_index(dir: &Path, own: Option<&Path>) -> io::Result<AreaIndex> {
    let mut index = AreaIndex::new();
    let mut problems = add_to_index(&mut index, definition_files(dir)?, false);
    if let Some(own) = own {
        problems.extend(add_to_index(&mut index, definition_files(own)?, true));
    }
    problems.iter().for_each(Problem::log);
    Ok(index)
}

/// In path order, so the same file wins on every machine when two change one thing
pub(crate) fn definition_files(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    if dir.exists() {
        toml_files(dir, &mut files)?;
    }
    Ok(files)
}

/// The app once moved edits of the old boss timers into these; nobody has to be told about them
pub(crate) fn is_retired_copy(path: &Path) -> bool {
    stem(path).is_some_and(|s| s.ends_with(".legacy_custom"))
}

fn stem(path: &Path) -> Option<&str> {
    path.file_stem()?.to_str()
}

/// Says which files are not used and why
pub(crate) fn add_to_index(
    index: &mut AreaIndex,
    files: impl IntoIterator<Item = PathBuf>,
    are_edits: bool,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut nameless = Vec::new();
    for path in files.into_iter().filter(|path| !is_retired_copy(path)) {
        match header(&path) {
            Ok((Some(area), _)) if area.area_id != ANY_AREA_ID || area.area_type == AreaType::TrainingDummy => {
                let entry = index.entry(area.area_id).or_insert_with(|| AreaIndexEntry {
                    name: area.name,
                    area_id: area.area_id,
                    files: Vec::new(),
                    edits: Vec::new(),
                });
                match are_edits {
                    true => entry.edits.push(path),
                    false => entry.files.push(path),
                }
            }
            Ok((_, has_bosses)) => nameless.extend(has_bosses.then_some(path)),
            Err(e) => problems.push(Problem::of_file(&path, Level::Error, "unreadable", e)),
        }
    }
    // Until 2026.12 the app wrote edits without an area, into a file named after the one they change
    for path in nameless {
        match entry_named_like(index, &path) {
            Some(entry) if are_edits => entry.edits.push(path),
            Some(entry) => entry.files.push(path),
            None => {
                let message = "without an `[area]` that has an `area_id` this file is never used".to_string();
                problems.push(Problem::of_file(&path, Level::Error, "no-area", message));
            }
        }
    }
    // The app writes into these, and what it saves has to count
    for entry in index.values_mut() {
        entry.edits.sort_by(|a, b| (is_custom(a), a).cmp(&(is_custom(b), b)));
    }
    problems
}

/// Named as the app names its own
pub(crate) fn is_custom(path: &Path) -> bool {
    stem(path).is_some_and(|s| s.ends_with("_custom"))
}

/// Prefers the folder of the same name: two areas may have files of one name
fn entry_named_like<'i>(index: &'i mut AreaIndex, path: &Path) -> Option<&'i mut AreaIndexEntry> {
    let name = stem(path)?.strip_suffix("_custom")?;
    let folder = path.parent().and_then(Path::file_name);
    index
        .values_mut()
        .filter(|entry| entry.files.iter().any(|file| stem(file) == Some(name)))
        .min_by_key(|entry| {
            let same_folder = entry
                .files
                .iter()
                .any(|f| f.parent().and_then(Path::file_name) == folder);
            (!same_folder, entry.area_id)
        })
}

/// The area of a file, and whether it has bosses
fn header(path: &Path) -> Result<(Option<AreaConfig>, bool), String> {
    let text = read_definition(path).map_err(|e| e.to_string())?;
    let read = || -> Result<_, DslError> {
        refuse_newer(&text)?;
        let source = Source::parse(&text)?;
        let area = match read_area(&source) {
            Some((area, _)) => area,
            None => None,
        };
        Ok((area, source.root().contains_key("boss")))
    };
    read().map_err(|e| e.to_string())
}

/// A mistake in one of its other fields must not cost the file: the id says where it belongs. None without `[area]`
pub(crate) fn read_area(source: &Source) -> Option<(Option<AreaConfig>, Option<toml::de::Error>)> {
    let raw = source.root().get("area")?;
    let error = match AreaConfig::deserialize(ValueDeserializer::from(raw.clone())) {
        Ok(area) => return Some((Some(area), None)),
        Err(error) => error,
    };
    let table = raw.get_ref().as_table();
    let field = |key: &str| Some(table?.get(key)?.get_ref());
    let id = field("area_id")
        .or_else(|| field("id"))
        .and_then(|id| id.as_integer()?.as_str().parse().ok());
    let area = id.map(|area_id: i64| AreaConfig {
        name: field("name")
            .and_then(|name| name.as_str())
            .map_or_else(|| format!("Area {area_id}"), String::from),
        area_id,
        ..Default::default()
    });
    Some((area, Some(error)))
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
