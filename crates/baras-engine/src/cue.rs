//! What a timer or effect asks the app to say or show, and each bar's memory of
//! what it has already said. Timers, priority blocks, effects and the editor
//! preview all count down and sound by the rules here.

use super::GameTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueSource {
    Timer,
    Effect,
}

/// One thing to play or show, once
#[derive(Debug, Clone)]
pub struct Cue {
    pub source: CueSource,
    /// Definition id
    pub id: String,
    pub time: GameTime,
    pub kind: CueKind,
    /// Never blank, whatever the kind
    pub speech: String,
}

#[derive(Debug, Clone)]
pub enum CueKind {
    /// Seconds left, said by a voice pack
    Countdown {
        seconds: u8,
        voice: String,
    },
    /// Relative path; without one the speech is spoken
    Sound {
        file: Option<String>,
    },
    Text(AlertText),
}

#[derive(Debug, Clone)]
pub struct AlertText {
    pub text: String,
    pub color: Option<[u8; 4]>,
    pub icon_ability_id: Option<u64>,
    /// Countdown alerts come again every tick under the same id; shown until this runs out
    pub remaining_secs: Option<f32>,
    /// Which of the definition's alerts it is. Each has a line of its own
    pub nth: usize,
}

/// An alert that may show, sound or both
#[derive(Debug, Clone)]
pub(crate) struct FiredAlert {
    pub id: String,
    pub name: String,
    pub text: String,
    pub color: Option<[u8; 4]>,
    pub timestamp: GameTime,
    pub alert_text_enabled: bool,
    pub audio_enabled: bool,
    pub audio_file: Option<String>,
    pub icon_ability_id: Option<u64>,
    pub remaining_secs: Option<f32>,
}

#[derive(Debug)]
pub(crate) struct CueQueue {
    source: CueSource,
    cues: Vec<Cue>,
}

impl CueQueue {
    pub fn new(source: CueSource) -> Self {
        Self {
            source,
            cues: Vec::new(),
        }
    }

    pub fn push(&mut self, alert: FiredAlert) {
        self.push_nth(0, alert);
    }

    pub fn push_nth(&mut self, nth: usize, alert: FiredAlert) {
        let speech = [&alert.text, &alert.name, &alert.id]
            .into_iter()
            .find(|s| !s.trim().is_empty())
            .cloned()
            .unwrap_or_default();
        let source = self.source;
        let cue = |kind| Cue {
            source,
            id: alert.id.clone(),
            time: alert.timestamp,
            kind,
            speech: speech.clone(),
        };
        if alert.audio_enabled {
            self.cues.push(cue(CueKind::Sound {
                file: alert.audio_file.clone(),
            }));
        }
        if alert.alert_text_enabled {
            let text = match alert.remaining_secs {
                Some(left) => format!("{} ({left:.1})", alert.text),
                None => alert.text.clone(),
            };
            self.cues.push(cue(CueKind::Text(AlertText {
                text,
                color: alert.color,
                icon_ability_id: alert.icon_ability_id,
                remaining_secs: alert.remaining_secs,
                nth,
            })));
        }
    }

    pub fn extend(&mut self, alerts: impl IntoIterator<Item = FiredAlert>) {
        for alert in alerts {
            self.push(alert);
        }
    }

    pub fn count(&mut self, id: String, seconds: u8, voice: String, time: GameTime) {
        self.cues.push(Cue {
            source: self.source,
            id,
            time,
            kind: CueKind::Countdown { seconds, voice },
            speech: seconds.to_string(),
        });
    }

    pub fn take(&mut self) -> Vec<Cue> {
        std::mem::take(&mut self.cues)
    }

    pub fn clear(&mut self) {
        self.cues.clear();
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CueState {
    /// Countdown numbers said: index 0 = "1", index 9 = "10"
    announced: [bool; 10],
    pub sound_fired: bool,
}

impl CueState {
    /// `start` 0 = countdown off. N is said while `remaining` is in [N, N+0.3), in step with the bar.
    pub fn countdown_due(&mut self, start: u8, remaining: f32) -> Option<u8> {
        for seconds in (1..=start.min(10)).rev() {
            let said = &mut self.announced[(seconds - 1) as usize];
            if (seconds as f32..seconds as f32 + 0.3).contains(&remaining) && !*said {
                *said = true;
                return Some(seconds);
            }
        }
        None
    }

    /// Plays it when due. Offset 0 belongs to the end itself: the owner plays it there.
    pub fn offset_due(&mut self, offset: u8, remaining: f32) -> bool {
        let due = offset > 0 && !self.sound_fired && remaining <= offset as f32 && remaining > 0.0;
        self.sound_fired |= due;
        due
    }

    pub(crate) fn skip_countdown(&mut self) {
        self.announced = [true; 10];
    }

    pub(crate) fn has_counted(&self) -> bool {
        self.announced.contains(&true)
    }

    pub fn absorb(&mut self, other: &CueState) {
        for (mine, theirs) in self.announced.iter_mut().zip(other.announced) {
            *mine |= theirs;
        }
        self.sound_fired |= other.sound_fired;
    }
}
