use super::text_alert;
use crate::cue::{Cue, FiredAlert};
use crate::effects::{ActiveEffect, AlertTrigger, EffectDefinition, EffectTracker};
use crate::game_time::GameTime;

impl EffectTracker {
    /// Everything due since the last call. Asking changes no effect: cues are made on ticks and log lines
    pub fn take_cues(&mut self) -> Vec<Cue> {
        self.cues.take()
    }

    /// The one place effects speak, but for their start. Only on ticks: a later line with the same timestamp may
    /// still refresh the effect
    pub(in crate::effects) fn alert_running_effects(&mut self, now: GameTime) {
        for (key, effect) in self.active_effects.iter_mut() {
            let def = self.definitions.def(key.def);
            self.cues.extend(ended(def, effect, now));
            // One removed by hand says nothing more
            if effect.is_removed() {
                continue;
            }
            self.cues.extend(countdown_text(def, effect, now));

            if !def.audio.enabled {
                continue;
            }
            let remaining_base = effect.remaining_base_secs(def, now).unwrap_or(0.0);
            if let Some(seconds) = effect.cue.countdown_due(def.audio.countdown_start, remaining_base) {
                let voice = def.audio.countdown_voice.clone();
                self.cues
                    .count(def.id.clone(), seconds, voice.unwrap_or_else(|| "Amy".to_string()), now);
            }
            if effect.cue.offset_due(def.audio.offset, remaining_base) {
                self.cues.push(FiredAlert {
                    color: Some(def.effective_color()),
                    icon_ability_id: Some(effect.icon_ability_id(def)),
                    ..sound_only(def, effect, now)
                });
            }
        }
    }
}

fn sound_only(def: &EffectDefinition, effect: &ActiveEffect, now: GameTime) -> FiredAlert {
    FiredAlert {
        alert_text_enabled: false,
        audio_enabled: true,
        audio_file: def.audio.file.clone(),
        ..text_alert(def, effect.is_republic, effect.display_text.clone(), now)
    }
}

/// Text and sound of any end but a silent discard, once. A no-duration effect only ends when removed
fn ended(def: &EffectDefinition, effect: &mut ActiveEffect, now: GameTime) -> Option<FiredAlert> {
    let base_ended = effect.remaining_base_secs(def, now).is_some_and(|left| left <= 0.0);
    if effect.on_end_alert_fired || !(base_ended || effect.is_removed()) {
        return None;
    }
    effect.on_end_alert_fired = true;
    let play_audio = def.audio.enabled && !effect.cue.sound_fired && def.audio.offset == 0;
    effect.cue.sound_fired |= play_audio;
    match &def.alert_text {
        Some(text) if def.alert_on == AlertTrigger::OnExpire => Some(FiredAlert {
            audio_enabled: play_audio,
            audio_file: def.audio.file.clone(),
            ..text_alert(
                def,
                effect.is_republic,
                effect.log_names().format(text, effect.stacks),
                now,
            )
        }),
        _ => play_audio.then(|| sound_only(def, effect, now)),
    }
}

/// Comes again every tick; the alerts overlay dedupes by id and suppresses at zero. Cooldowns count down the BASE
/// cooldown, not the ready-state tail.
fn countdown_text(def: &EffectDefinition, effect: &ActiveEffect, now: GameTime) -> Option<FiredAlert> {
    if def.alert_on != AlertTrigger::Countdown || !effect.is_displayed() {
        return None;
    }
    let window = def.alert_countdown_secs?;
    let remaining_base = effect.remaining_base_secs(def, now)?;
    if remaining_base <= 0.0 || remaining_base > window {
        return None;
    }
    let text = def
        .alert_text
        .as_deref()
        .unwrap_or_else(|| def.name_for(effect.is_republic));
    Some(FiredAlert {
        remaining_secs: Some(remaining_base),
        ..text_alert(
            def,
            effect.is_republic,
            effect.log_names().format(text, effect.stacks),
            now,
        )
    })
}
