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

/// A text-to-speech voice installed on this computer
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceOption {
    pub id: String,
    pub name: String,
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

    /// A `VoiceOption` id; empty = the system's default voice
    #[serde(default)]
    pub tts_voice: String,

    /// Percent of normal speed
    #[serde(default = "default_tts_rate")]
    pub tts_rate: u8,

    /// Sound files play at a similar loudness; text-to-speech is not touched
    #[serde(default)]
    pub normalize_loudness: bool,
}

fn default_tts_rate() -> u8 {
    100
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
            tts_voice: String::new(),
            tts_rate: 100,
            normalize_loudness: false,
        }
    }
}
