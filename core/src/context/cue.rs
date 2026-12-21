//! What a timer or effect asks the app to say or show, and each bar's memory of
//! what it has already said. Timers, priority blocks, effects and the editor
//! preview all count down and sound by the rules here.

use chrono::NaiveDateTime;

/// Something for the app to play or show now
#[derive(Debug, Clone)]
pub enum Cue {
    /// Voice-pack number for the seconds left
    Countdown { name: String, seconds: u8, voice: String },
    /// Alert text, a sound, or both
    Alert(FiredAlert),
}

/// A fired alert (ephemeral notification, not a countdown timer)
#[derive(Debug, Clone)]
pub struct FiredAlert {
    pub id: String,
    pub name: String,
    pub text: String,
    pub color: Option<[u8; 4]>,
    pub timestamp: NaiveDateTime,
    /// Whether this alert should display text in the overlay
    pub alert_text_enabled: bool,
    /// Whether audio is enabled for this alert
    pub audio_enabled: bool,
    /// Optional custom audio file for this alert (relative path); without one the text is spoken
    pub audio_file: Option<String>,
    /// Optional ability ID for icon display in the alerts overlay
    pub icon_ability_id: Option<u64>,
    /// For live-updating countdown alerts: seconds until this alert should
    /// be auto-suppressed by the overlay (no fade). `None` for normal alerts.
    pub remaining_secs: Option<f32>,
}

/// What one bar has already said
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CueState {
    /// Countdown numbers said: index 0 = "1", index 9 = "10"
    announced: [bool; 10],
    /// Its sound has played
    pub sound_fired: bool,
}

impl CueState {
    /// The countdown number due at `remaining` and not yet said (`start` 0 = countdown off).
    /// N is said while `remaining` is in [N, N+0.3), in step with the number on the bar.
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

    /// Whether the sound is due `offset` seconds before the end, which plays it.
    /// An offset of 0 means the sound belongs to the end itself: the owner plays it there.
    pub fn offset_due(&mut self, offset: u8, remaining: f32) -> bool {
        let due = offset > 0 && !self.sound_fired && remaining <= offset as f32 && remaining > 0.0;
        self.sound_fired |= due;
        due
    }

    /// Stay quiet for the rest of this countdown
    pub(crate) fn skip_countdown(&mut self) {
        self.announced = [true; 10];
    }

    /// A countdown number has been said (or skipped)
    pub(crate) fn has_counted(&self) -> bool {
        self.announced.contains(&true)
    }

    /// Carry on from what `other` already said
    pub fn absorb(&mut self, other: &CueState) {
        for (mine, theirs) in self.announced.iter_mut().zip(other.announced) {
            *mine |= theirs;
        }
        self.sound_fired |= other.sound_fired;
    }
}
