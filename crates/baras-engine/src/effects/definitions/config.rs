use serde::{Deserialize, Serialize};

use super::old_alerts;
use crate::dsl::rules::refuse_bad_effects;
use crate::dsl::{DslError, first_version, newer_version};

pub use crate::dsl::EntityFilter;
pub use crate::dsl::{AbilitySelector, EffectSelector};
pub use baras_types::{AlertMoment, DisplayTarget, EffectDefinition, RefreshAbility, RefreshScope, RefreshTrigger};

/// Language of effect definitions. Version 2 reads the same as 1: exports have carried it since the user's
/// override file moved to format 2. 3: `icd_secs` became `retrigger_lockout_secs`, which effects have too,
/// and one alert became the list `alerts`.
pub const EFFECTS_DSL_VERSION: u32 = 3;

pub fn parse_effect_definitions(content: &str) -> Result<DefinitionConfig, DslError> {
    let config = parse_unchecked(content)?;
    refuse_bad_effects(&config.effects)?;
    Ok(config)
}

/// With whatever numbers it holds
pub(crate) fn parse_unchecked(content: &str) -> Result<DefinitionConfig, DslError> {
    let newer = |version| DslError::Newer {
        version,
        supported: EFFECTS_DSL_VERSION,
    };
    match toml::from_str::<DefinitionConfig>(content) {
        Ok(config) if config.version > EFFECTS_DSL_VERSION => Err(newer(config.version)),
        Ok(mut config) => {
            old_alerts::upgrade_file(content, &mut config.effects)?;
            Ok(config)
        }
        Err(e) => Err(newer_version(content, EFFECTS_DSL_VERSION).map_or(DslError::Parse(e), newer)),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DefinitionConfig {
    #[serde(default = "first_version")]
    pub version: u32,

    #[serde(default, rename = "effect")]
    pub effects: Vec<EffectDefinition>,
}
