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
    pub fn name(&self) -> &str {
        match self {
            Self::Countdown { timer_name, .. } => timer_name,
            Self::Alert { text, .. } | Self::Speak { text } => text,
        }
    }

    pub fn of(cue: &baras_engine::Cue) -> Option<Self> {
        use baras_engine::CueKind;
        match &cue.kind {
            CueKind::Countdown { seconds, voice } => Some(Self::Countdown {
                timer_name: cue.id.clone(),
                seconds: *seconds,
                voice_pack: voice.clone(),
            }),
            CueKind::Sound { file } => Some(Self::Alert {
                text: cue.speech.clone(),
                custom_sound: file.clone(),
            }),
            CueKind::Text(_) => None,
        }
    }
}
