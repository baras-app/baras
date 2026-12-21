use crate::serde_defaults::default_true;
use serde::{Deserialize, Serialize};

/// Plays nothing (countdown voice only); an unset file speaks the entry's name instead
pub const NO_SOUND: &str = "none";

// ─────────────────────────────────────────────────────────────────────────────
// Sound Picker
// ─────────────────────────────────────────────────────────────────────────────

/// `folder` is the bundled subdirectory under `assets/`, also the persisted prefix (`"sounds/Alert.mp3"`)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundCategory {
    pub name: String,
    pub folder: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,

    /// 0-200; 100 = natural loudness, above amplifies
    #[serde(default = "default_audio_volume")]
    pub volume: u8,

    /// For alerts without a sound file and countdowns without a voice pack
    #[serde(default = "default_true", alias = "alerts_enabled")]
    pub tts_enabled: bool,
}

fn default_audio_volume() -> u8 {
    80
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: 80,
            tts_enabled: true,
        }
    }
}
