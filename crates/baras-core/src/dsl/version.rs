use serde::Deserialize;

use super::rules::refuse_bad_bosses;
use super::{BossConfig, DslError};

/// Raised for renames, removals, new trigger types and any new field that narrows when something fires
pub const ENCOUNTER_DSL_VERSION: u32 = 1;

#[derive(Deserialize)]
struct FileVersion {
    #[serde(default = "first_version")]
    version: u32,
}

pub(crate) fn first_version() -> u32 {
    1
}

/// The file's version when it is above `supported`. Read on its own: a newer file may not parse otherwise.
pub(crate) fn newer_version(content: &str, supported: u32) -> Option<u32> {
    toml::from_str::<FileVersion>(content)
        .ok()
        .map(|f| f.version)
        .filter(|v| *v > supported)
}

pub(crate) fn refuse_newer(content: &str) -> Result<(), DslError> {
    match newer_version(content, ENCOUNTER_DSL_VERSION) {
        Some(version) => Err(DslError::Newer {
            version,
            supported: ENCOUNTER_DSL_VERSION,
        }),
        None => Ok(()),
    }
}

pub fn parse_boss_config(content: &str) -> Result<BossConfig, DslError> {
    let config = parse_unchecked(content)?;
    refuse_bad_bosses(&config.bosses)?;
    Ok(config)
}

/// With whatever numbers it holds
pub(crate) fn parse_unchecked(content: &str) -> Result<BossConfig, DslError> {
    match toml::from_str::<BossConfig>(content) {
        Ok(config) if config.version > ENCOUNTER_DSL_VERSION => Err(DslError::Newer {
            version: config.version,
            supported: ENCOUNTER_DSL_VERSION,
        }),
        Ok(config) => Ok(config),
        Err(e) => {
            refuse_newer(content)?;
            Err(e.into())
        }
    }
}
