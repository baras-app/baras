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
            match self.play(&event, &settings) {
                Ok(plays) => tracing::debug!(cue = event.name(), plays, volume = settings.volume, "Audio cue"),
                Err(reason) => tracing::debug!(cue = event.name(), reason, "Audio cue not played"),
            }
        }
    }

    /// What it plays, or why it plays nothing
    fn play(&mut self, event: &AudioEvent, settings: &AudioSettings) -> Result<String, &'static str> {
        if !settings.enabled {
            return Err("audio is off");
        }
        match event {
            AudioEvent::Countdown {
                seconds, voice_pack, ..
            } => match self.countdown_voice(voice_pack, *seconds) {
                Some(path) => {
                    super::play_file(path, settings.volume, settings.normalize_loudness);
                    Ok(format!("{voice_pack}/{seconds}.mp3"))
                }
                None => self.speak(&seconds.to_string(), settings),
            },
            AudioEvent::Alert {
                custom_sound: Some(file),
                ..
            } => {
                if file == baras_types::NO_SOUND {
                    return Err("set to no sound");
                }
                let path = super::resolve_sound_path(file, &self.user_sounds_dir, &self.bundled_sounds_dir)
                    .ok_or("sound file not found")?;
                super::play_file(path, settings.volume, settings.normalize_loudness);
                Ok(file.clone())
            }
            AudioEvent::Alert { text, .. } | AudioEvent::Speak { text } => self.speak(text, settings),
        }
    }

    fn speak(&mut self, text: &str, settings: &AudioSettings) -> Result<String, &'static str> {
        if !settings.tts_enabled {
            return Err("speech is off");
        }
        self.speaker.speak(text, settings);
        Ok(format!("speech: {text}"))
    }

    /// Voice packs are subfolders of `sounds/` with per-second `1.mp3`, `2.mp3`, ... files.
    fn countdown_voice(&self, voice: &str, seconds: u8) -> Option<PathBuf> {
        let file = format!("{voice}/{seconds}.mp3");
        [
            self.user_sounds_dir.join(&file),
            self.bundled_sounds_dir.join("sounds").join(&file),
        ]
        .into_iter()
        .find(|path| path.exists())
    }
}

pub type AudioSender = mpsc::Sender<AudioEvent>;

pub fn create_audio_channel() -> (AudioSender, mpsc::Receiver<AudioEvent>) {
    mpsc::channel(64)
}
