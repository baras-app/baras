use crate::cue::{Cue, FiredAlert};
use crate::effects::EffectTracker;
use crate::game_time::GameTime;

impl EffectTracker {
    /// Everything due since the last call. Asking changes no effect: cues are made on ticks and log lines
    pub fn take_cues(&mut self) -> Vec<Cue> {
        self.cues.take()
    }

    /// Countdown numbers and offset warnings, off the base time left (without the ready state). Only on ticks:
    /// a later line with the same timestamp may still refresh the effect
    pub(in crate::effects) fn cue_running_effects(&mut self, now: GameTime) {
        for effect in self.active_effects.values_mut() {
            // an effect removed by hand says nothing more
            if !effect.audio_enabled || effect.is_removed() {
                continue;
            }
            let remaining_total = effect.remaining_secs(now).unwrap_or(0.0);
            let remaining_base = effect.remaining_base_secs(remaining_total);

            if let Some(seconds) = effect.cue.countdown_due(effect.countdown_start, remaining_base) {
                let voice = effect.countdown_voice.clone();
                self.cues.count(effect.definition_id.clone(), seconds, voice, now);
            }
            if effect.cue.offset_due(effect.audio_offset, remaining_base) {
                self.cues.push(FiredAlert {
                    id: effect.definition_id.clone(),
                    name: effect.name.clone(),
                    text: effect.display_text.clone(),
                    color: Some(effect.color),
                    timestamp: now,
                    alert_text_enabled: false,
                    audio_enabled: true,
                    audio_file: effect.audio_file.clone(),
                    icon_ability_id: Some(effect.icon_ability_id),
                    remaining_secs: None,
                });
            }
        }
    }
}
