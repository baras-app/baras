use crate::cue::FiredAlert;
use crate::effects::{AlertTrigger, EffectTracker, alerts};
use crate::game_time::GameTime;

/// After the duration timer expires, `refresh_abilities` can still revive the effect for this long: the
/// timer is a heuristic and the in-game buff may outlast it. `EffectRemoved` removes immediately.
const TIMER_EXPIRY_GRACE_MS: i64 = 8000;

impl EffectTracker {
    pub fn tick_at(&mut self, now: GameTime) {
        let (opened_at, session_ended_at) = (self.opened_at, self.session_ended_at);
        for (key, effect) in self.active_effects.iter_mut() {
            let stale = match effect.expires_at {
                Some(at) => Some(at) <= opened_at,
                None => Some(effect.last_refreshed_at) <= session_ended_at,
            };
            if stale {
                effect.discard();
                continue;
            }
            // Timer expiry is a heuristic: mark timer_expired so refresh_abilities can still revive it,
            // then hard-remove after the grace period.
            if !effect.is_removed() && effect.has_duration_expired(now) {
                effect.mark_timer_expired();

                if let Some(expires_at) = effect.expires_at {
                    let since_expiry_ms = (now - expires_at).num_milliseconds();
                    if since_expiry_ms > TIMER_EXPIRY_GRACE_MS {
                        effect.mark_removed();
                    }
                }
            }

            // The single owner of expiration audio (any end but a silent discard): the effect may be dropped
            // below before any audio poll sees it. A no-duration effect only ends when removed.
            let base_ended = effect
                .remaining_secs(now)
                .is_some_and(|remaining| effect.has_base_duration_ended(remaining));
            if effect.on_end_alert_fired || !(base_ended || effect.is_removed()) {
                continue;
            }
            effect.on_end_alert_fired = true;
            let play_audio = effect.audio_enabled && !effect.cue.sound_fired && effect.audio_offset == 0;
            effect.cue.sound_fired |= play_audio;
            let def = self.definitions.def(key.def);
            let alert = match &def.alert_text {
                Some(text) if def.alert_on == AlertTrigger::OnExpire => {
                    let text = effect.log_names().format(text, effect.stacks);
                    alerts::text_alert(def, text, now)
                }
                _ if play_audio => FiredAlert {
                    alert_text_enabled: false,
                    ..alerts::text_alert(def, effect.display_text.clone(), now)
                },
                _ => continue,
            };
            self.cues.push(FiredAlert {
                audio_enabled: play_audio,
                audio_file: effect.audio_file.clone(),
                ..alert
            });
        }

        // Each tick pushes a fresh countdown alert; the alerts overlay dedupes by id and suppresses at
        // zero. Cooldowns count down the BASE cooldown, not the ready-state tail.
        for (key, effect) in &self.active_effects {
            if !effect.is_displayed() {
                continue;
            }
            let def = self.definitions.def(key.def);
            if def.alert_on != AlertTrigger::Countdown {
                continue;
            }
            let Some(window) = def.alert_countdown_secs else {
                continue;
            };
            if window <= 0.0 {
                continue;
            }
            let Some(remaining_total) = effect.remaining_secs(now) else {
                continue;
            };
            let remaining_base = effect.remaining_base_secs(remaining_total);
            if remaining_base <= 0.0 || remaining_base > window {
                continue;
            }

            let raw_name = def.alert_text.as_deref().unwrap_or(&def.name);
            let text = effect.log_names().format(raw_name, effect.stacks);
            self.cues.push(FiredAlert {
                remaining_secs: Some(remaining_base),
                ..alerts::text_alert(def, text, now)
            });
        }

        self.active_effects.retain(|_, effect| !effect.is_removed());

        self.cue_running_effects(now);
    }
}
