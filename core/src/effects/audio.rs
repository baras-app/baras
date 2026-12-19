//! Effect cues: the alerts `tick()` fired, and per poll the countdown numbers and
//! offset warnings. Expiration sounds are emitted by `tick()` as alerts, since
//! the effect may be gone by the next poll.

use chrono::NaiveDateTime;

use super::EffectTracker;
use crate::context::{Cue, FiredAlert};

impl EffectTracker {
    /// Everything to play or show now (interpolated game time). Called on every service poll.
    pub fn take_cues(&mut self) -> Vec<Cue> {
        let mut cues: Vec<Cue> = self.take_fired_alerts().into_iter().map(Cue::Alert).collect();
        if let Some(now) = self.interpolated_game_time() {
            cues.extend(self.take_audio_at(now));
        }
        cues
    }

    /// Whether a live effect has audio due within the next slow poll (countdown,
    /// offset warning or expiration sound): the service polls fast while true so
    /// countdown windows aren't skipped, and idles otherwise.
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

    /// Countdown numbers and offset sounds due at `now`, off the base time left
    /// (without the ready state); marks what it returns as played.
    pub fn take_audio_at(&mut self, now: NaiveDateTime) -> Vec<Cue> {
        let mut out = Vec::new();
        for effect in self.active_effects_mut() {
            // an effect removed by hand says nothing more
            if !effect.audio_enabled || effect.is_removed() {
                continue;
            }
            let remaining_total = effect.remaining_secs(now).unwrap_or(0.0);
            let remaining_base = effect.remaining_base_secs(remaining_total);

            if let Some(seconds) = effect.cue.countdown_due(effect.countdown_start, remaining_base) {
                out.push(Cue::Countdown {
                    name: effect.display_text.clone(),
                    seconds,
                    voice: effect.countdown_voice.clone(),
                });
            }
            if effect.cue.offset_due(effect.audio_offset, remaining_base) {
                out.push(Cue::Alert(FiredAlert {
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
                }));
            }
        }
        out
    }
}
