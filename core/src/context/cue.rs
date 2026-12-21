//! What a timer or effect asks the app to say or show, and each bar's memory of
//! what it has already said. Timers, priority blocks, effects and the editor
//! preview all count down and sound by the rules here.

use chrono::NaiveDateTime;

#[derive(Debug, Clone)]
pub enum Cue {
    /// Voice-pack number for the seconds left
    Countdown {
        name: String,
        seconds: u8,
        voice: String,
    },
    Alert(FiredAlert),
}

#[derive(Debug, Clone)]
pub struct FiredAlert {
    pub id: String,
    pub name: String,
    pub text: String,
    pub color: Option<[u8; 4]>,
    pub timestamp: NaiveDateTime,
    pub alert_text_enabled: bool,
    pub audio_enabled: bool,
    /// Relative path; without one the text is spoken
    pub audio_file: Option<String>,
    pub icon_ability_id: Option<u64>,
    /// Countdown alerts: seconds until the overlay auto-suppresses it (no fade)
    pub remaining_secs: Option<f32>,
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
