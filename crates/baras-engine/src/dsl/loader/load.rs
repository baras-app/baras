use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::dsl::{AreaConfig, BossConfig, BossEncounterDefinition, DslError, parse_boss_config};

#[derive(Debug, thiserror::Error)]
#[error("could not read {}: {reason}", crate::shown(.path))]
pub struct FileError {
    pub path: PathBuf,
    #[source]
    pub reason: FileProblem,
}

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub enum FileProblem {
    Read(io::Error),
    Invalid(DslError),
}

/// One file on its own, with every mistake an error
pub fn load_bosses_from_file(path: &Path) -> Result<Vec<BossEncounterDefinition>, FileError> {
    let config = read_boss_config(path)?;
    Ok(bosses_in_area(config.bosses, config.area.as_ref()))
}

/// A definition file or a boss model, from disk or from the ones inside the program
pub(crate) fn read_definition(path: &Path) -> io::Result<Cow<'static, str>> {
    #[cfg(feature = "bundled")]
    if let Some(text) = crate::dsl::bundled::text(path) {
        return Ok(Cow::Borrowed(text));
    }
    fs::read_to_string(path).map(Cow::Owned)
}

/// The boss model that belongs to a definition file
pub(crate) fn model_path_for(definition: &Path) -> PathBuf {
    definition.with_extension("model.json")
}

pub(in crate::dsl) fn definition_exists(path: &Path) -> bool {
    #[cfg(feature = "bundled")]
    if crate::dsl::bundled::text(path).is_some() {
        return true;
    }
    path.exists()
}

fn read_boss_config(path: &Path) -> Result<BossConfig, FileError> {
    let at = |reason| FileError {
        path: path.to_path_buf(),
        reason,
    };
    let content = read_definition(path).map_err(|e| at(FileProblem::Read(e)))?;
    parse_boss_config(&content).map_err(|e| at(FileProblem::Invalid(e)))
}

pub(in crate::dsl) fn bosses_in_area(
    mut bosses: Vec<BossEncounterDefinition>,
    area: Option<&AreaConfig>,
) -> Vec<BossEncounterDefinition> {
    if let Some(area) = area {
        for boss in &mut bosses {
            if boss.area_name.is_empty() {
                boss.area_name = area.name.clone();
            }
            if boss.area_id == 0 {
                boss.area_id = area.area_id;
            }
            boss.area_type = area.area_type;
        }
    }
    bosses
}

pub fn load_area_config(path: &Path) -> Result<Option<AreaConfig>, FileError> {
    Ok(read_boss_config(path)?.area)
}
