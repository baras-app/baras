#[derive(Debug, Clone)]
pub enum AudioEvent {
    Countdown {
        timer_name: String,
        seconds: u8,
        voice_pack: String,
    },

    Alert {
        text: String,
        /// Relative to sounds dir
        custom_sound: Option<String>,
    },

    Speak {
        text: String,
    },
}

impl AudioEvent {
    pub fn of(cue: &baras_core::timers::Cue) -> Option<Self> {
        use baras_core::timers::Cue;
        match cue {
            Cue::Countdown { name, seconds, voice } => Some(Self::Countdown {
                timer_name: name.clone(),
                seconds: *seconds,
                voice_pack: voice.clone(),
            }),
            Cue::Alert(alert) => alert.audio_enabled.then(|| Self::Alert {
                text: alert.text.clone(),
                custom_sound: alert.audio_file.clone(),
            }),
        }
    }
}
