use std::path::PathBuf;
use std::sync::Arc;

use baras_types::AudioSettings;
use tokio::sync::mpsc;

use crate::state::SharedState;

use super::events::AudioEvent;
use super::speech::Speaker;

pub struct AudioService {
    event_rx: mpsc::Receiver<AudioEvent>,

    /// Audio settings are read fresh per event so config changes apply immediately
    shared: Arc<SharedState>,

    /// Overrides bundled for the General category
    user_sounds_dir: PathBuf,

    /// Parent of `sounds/` and `mechanic-sounds/`
    bundled_sounds_dir: PathBuf,

    speaker: Speaker,
}

impl AudioService {
    pub fn new(
        event_rx: mpsc::Receiver<AudioEvent>,
        shared: Arc<SharedState>,
        user_sounds_dir: PathBuf,
        bundled_sounds_dir: PathBuf,
    ) -> Self {
        Self {
            event_rx,
            shared,
            user_sounds_dir,
            bundled_sounds_dir,
            speaker: Speaker::new(),
        }
    }

    pub async fn run(mut self) {
        while let Some(event) = self.event_rx.recv().await {
            let settings = self.shared.config.read().await.audio.clone();
            if !settings.enabled {
                continue;
            }

            match &event {
                AudioEvent::Countdown {
                    timer_name: _,
                    seconds,
                    voice_pack,
                } => {
                    if !self.play_countdown_voice(voice_pack, *seconds, &settings) && settings.tts_enabled {
                        self.speaker.speak(&seconds.to_string(), &settings);
                    }
                }

                AudioEvent::Alert { text, custom_sound } => {
                    if let Some(sound_file) = custom_sound {
                        if sound_file != baras_types::NO_SOUND {
                            self.play_custom_sound(sound_file, &settings);
                        }
                    } else if settings.tts_enabled {
                        self.speaker.speak(text, &settings);
                    }
                }

                AudioEvent::Speak { text } => {
                    if settings.tts_enabled {
                        self.speaker.speak(text, &settings);
                    }
                }
            }
        }
    }

    /// Voice packs are subfolders of `sounds/` with per-second `1.mp3`, `2.mp3`, ... files.
    fn play_countdown_voice(&self, voice: &str, seconds: u8, settings: &AudioSettings) -> bool {
        let filename = format!("{}.mp3", seconds);
        let user_path = self.user_sounds_dir.join(voice).join(&filename);
        let bundled_path = self.bundled_sounds_dir.join("sounds").join(voice).join(&filename);

        let path = if user_path.exists() {
            user_path
        } else if bundled_path.exists() {
            bundled_path
        } else {
            return false;
        };

        super::play_file(path, settings.volume, settings.normalize_loudness);
        true
    }

    /// Folder-relative refs, legacy bare filenames, or absolute paths: see [`super::resolve_sound_path`].
    fn play_custom_sound(&self, filename: &str, settings: &AudioSettings) {
        let Some(path) = super::resolve_sound_path(filename, &self.user_sounds_dir, &self.bundled_sounds_dir) else {
            return;
        };

        super::play_file(path, settings.volume, settings.normalize_loudness);
    }
}

pub type AudioSender = mpsc::Sender<AudioEvent>;

pub fn create_audio_channel() -> (AudioSender, mpsc::Receiver<AudioEvent>) {
    mpsc::channel(64)
}
