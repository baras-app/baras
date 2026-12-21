//! Shared audio configuration for timers, effects, and alerts

use serde::{Deserialize, Serialize};

/// Audio configuration shared by timers, effects, and alerts
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AudioConfig {
    /// Master toggle for audio on this item
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub enabled: bool,

    /// Audio file to play. Folder-relative under `assets/`
    /// (e.g. `"sounds/Alert.mp3"`, `"mechanic-sounds/Acid Deluge.mp3"`).
    /// A bare filename (no `/`) is resolved against the General `sounds/`
    /// folder for backward compatibility; an absolute path is used verbatim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,

    /// Seconds before expiration to play audio (0 = on expiration)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_u8")]
    pub offset: u8,

    /// Start countdown audio at N seconds remaining (0 = disabled)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_u8")]
    pub countdown_start: u8,

    /// Voice pack for countdown (None = default)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub countdown_voice: Option<String>,

    /// Alert text to display on alert overlay when effect triggers.
    /// If non-empty, sends this text to the alert overlay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_text: Option<String>,
}

impl AudioConfig {
    /// Returns true if all fields are at their default values
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
