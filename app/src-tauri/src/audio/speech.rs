use baras_types::{AudioSettings, VoiceOption};

/// Windows and macOS speak through the system engine
#[cfg(not(target_os = "linux"))]
pub struct Speaker {
    /// None if initialization failed
    engine: Option<tts::Tts>,
    voice: String,
}

#[cfg(not(target_os = "linux"))]
impl Speaker {
    pub fn new() -> Self {
        Self {
            engine: tts::Tts::default().ok(),
            voice: String::new(),
        }
    }

    pub fn speak(&mut self, text: &str, settings: &AudioSettings) {
        if self.voice != settings.tts_voice {
            self.use_voice(&settings.tts_voice);
        }
        let Some(tts) = self.engine.as_mut() else {
            tracing::warn!("Not spoken: no speech engine");
            return;
        };
        // Engines can't amplify past their max, so 100-200 is full engine volume
        let (min, max) = (tts.min_volume(), tts.max_volume());
        let _ = tts.set_volume(min + (max - min) * f32::from(settings.volume.min(100)) / 100.0);
        let rate = tts.normal_rate() * f32::from(settings.tts_rate) / 100.0;
        let _ = tts.set_rate(rate.clamp(tts.min_rate(), tts.max_rate()));
        if let Err(e) = tts.speak(text, false) {
            tracing::warn!(error = %e, "Not spoken");
        }
    }

    /// The engine can't be set back to the system default voice, so each change starts from a new one
    fn use_voice(&mut self, id: &str) {
        self.voice = id.to_string();
        let Ok(mut engine) = tts::Tts::default() else { return };
        if !id.is_empty()
            && let Some(voice) = voices(&engine).iter().find(|v| v.id() == id)
        {
            let _ = engine.set_voice(voice);
        }
        self.engine = Some(engine);
    }
}

/// The engine of old macOS versions panics when asked for its voices
#[cfg(not(target_os = "linux"))]
fn voices(engine: &tts::Tts) -> Vec<tts::Voice> {
    if !engine.supported_features().voice {
        return Vec::new();
    }
    engine.voices().unwrap_or_default()
}

#[cfg(not(target_os = "linux"))]
pub fn list_voices() -> Vec<VoiceOption> {
    let Ok(engine) = tts::Tts::default() else {
        return Vec::new();
    };
    let mut options: Vec<VoiceOption> = voices(&engine)
        .iter()
        .map(|v| VoiceOption {
            id: v.id(),
            name: format!("{} ({})", v.name(), v.language()),
        })
        .collect();
    options.sort_by(|a, b| a.name.cmp(&b.name));
    options
}

/// Linux speaks through the `espeak` command
#[cfg(target_os = "linux")]
pub struct Speaker;

#[cfg(target_os = "linux")]
impl Speaker {
    pub fn new() -> Self {
        Self
    }

    pub fn speak(&mut self, text: &str, settings: &AudioSettings) {
        const NORMAL_WPM: u32 = 175;

        let mut command = std::process::Command::new("espeak");
        // espeak's own amplitude scale is the slider's: 0-200, 100 = normal
        command.arg("-a").arg(settings.volume.to_string());
        if settings.tts_rate != 100 {
            let wpm = NORMAL_WPM * u32::from(settings.tts_rate) / 100;
            command.arg("-s").arg(wpm.to_string());
        }
        if !settings.tts_voice.is_empty() {
            command.arg("-v").arg(&settings.tts_voice);
        }
        // Text starting with "-" would otherwise be read as an option
        command.arg("--").arg(text);
        std::thread::spawn(move || match command.output() {
            Ok(output) if output.status.success() => {}
            Ok(output) => tracing::warn!(status = %output.status, "Not spoken: espeak failed"),
            Err(e) => tracing::warn!(error = %e, "Not spoken: espeak did not start"),
        });
    }
}

#[cfg(target_os = "linux")]
pub fn list_voices() -> Vec<VoiceOption> {
    let Ok(output) = std::process::Command::new("espeak").arg("--voices").output() else {
        return Vec::new();
    };
    // Columns: Pty Language Age/Gender VoiceName File
    let mut options: Vec<VoiceOption> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut columns = line.split_whitespace();
            let id = columns.nth(1)?.to_string();
            let name = columns.nth(1)?.replace('_', " ");
            Some(VoiceOption { id, name })
        })
        .collect();
    // Two dialects can share a language code, which is all espeak is given to pick by
    options.sort_by(|a, b| a.id.cmp(&b.id));
    options.dedup_by(|a, b| a.id == b.id);
    options.sort_by(|a, b| a.name.cmp(&b.name));
    options
}
