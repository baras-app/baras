use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AudioConfig {
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub enabled: bool,

    /// Relative to `assets/` (`"sounds/Alert.mp3"`); a bare filename resolves against `sounds/`, an absolute path is
    /// used verbatim
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,

    /// Seconds before expiration (0 = on expiration)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_u8")]
    pub offset: u8,

    /// Seconds remaining (0 = disabled)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_u8")]
    pub countdown_start: u8,

    /// None = default
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub countdown_voice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_text: Option<String>,
}

impl AudioConfig {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
