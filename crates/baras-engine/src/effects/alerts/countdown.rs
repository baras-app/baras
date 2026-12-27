use baras_types::EffectAlert;

use crate::cue::CueState;

/// A number is said a little before the bar shows it, see `CueState::countdown_due`
const NUMBER_LEAD_SECS: f32 = 0.3;

pub(super) fn is_near(alert: &EffectAlert, left: f32) -> bool {
    let lead = alert.countdown_voice.as_ref().map_or(0.0, |_| NUMBER_LEAD_SECS);
    alert.secs.is_some_and(|secs| left <= secs + lead)
}

/// What one countdown alert did since the effect was last refreshed
#[derive(Debug, Clone, Copy, Default)]
pub(in crate::effects) struct CountdownCue {
    said: CueState,
    /// Asked once, when it begins: it may speak
    may_speak: Option<bool>,
}

/// What is due now
pub(super) struct Due {
    pub number: Option<u8>,
    pub sound: bool,
    pub text: bool,
}

impl CountdownCue {
    /// Once it `is_near`
    pub(super) fn due(&mut self, alert: &EffectAlert, left: f32, may_speak: impl FnOnce() -> bool) -> Option<Due> {
        let secs = alert.secs?;
        if !*self.may_speak.get_or_insert_with(may_speak) {
            return None;
        }
        let is_open = left <= secs;
        let number = (alert.countdown_voice.as_ref()).and_then(|_| self.said.countdown_due(secs.min(10.0) as u8, left));
        let sound = is_open && alert.sound.is_some() && !self.said.sound_fired;
        self.said.sound_fired |= sound;
        Some(Due {
            number,
            sound,
            text: is_open && (alert.text.is_some() || !alert.is_audible()),
        })
    }
}
