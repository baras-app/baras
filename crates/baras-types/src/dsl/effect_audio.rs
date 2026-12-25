use serde::{Deserialize, Serialize};

/// The switch for all sounds of an effect. On without a sound in its alerts, the effect speaks its text at the end
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EffectAudio {
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub enabled: bool,
}

impl EffectAudio {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
