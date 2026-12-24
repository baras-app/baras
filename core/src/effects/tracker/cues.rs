use super::*;

impl EffectTracker {
    /// Everything due since the last call. Asking changes no effect: cues are made on ticks and log lines
    pub fn take_cues(&mut self) -> Vec<Cue> {
        self.cues.take()
    }

    /// Countdown, offset warning or expiration sound within the next slow poll: the service polls fast while
    /// true so countdown windows aren't skipped.
    pub fn has_pending_audio(&self) -> bool {
        // Covers the 500ms idle poll with margin
        const LEAD_SECS: f32 = 1.0;
        let Some(now) = self.interpolated_game_time() else {
            return false;
        };
        self.active_effects().any(|e| {
            if !e.audio_enabled || e.is_removed() {
                return false;
            }
            let Some(total) = e.remaining_secs(now) else {
                return false;
            };
            let remaining = e.remaining_base_secs(total);
            let offset = if e.cue.sound_fired { 0 } else { e.audio_offset };
            let lead = offset.max(e.countdown_start.min(10)) as f32 + LEAD_SECS;
            remaining <= lead && (remaining > 0.0 || !e.cue.sound_fired)
        })
    }

    /// Countdown numbers and offset warnings, off the base time left (without the ready state). Only on ticks:
    /// a later line with the same timestamp may still refresh the effect
    pub(super) fn cue_running_effects(&mut self, now: NaiveDateTime) {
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
