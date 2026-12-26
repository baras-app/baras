use crate::effects::{EffectTracker, EndCause};
use crate::game_time::GameTime;

/// After the duration timer expires, `refresh_abilities` can still revive the effect for this long: the
/// timer is a heuristic and the in-game buff may outlast it. `EffectRemoved` removes immediately.
const TIMER_EXPIRY_GRACE_MS: i64 = 8000;

impl EffectTracker {
    pub fn tick_at(&mut self, now: GameTime) {
        let (opened_at, session_ended_at) = (self.opened_at, self.session_ended_at);
        for (key, effect) in &mut self.active_effects {
            effect.recharge(self.definitions.def(key.def), &self.timing, &self.players, now);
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
                        effect.end(EndCause::Expired);
                    }
                }
            }
        }

        self.players.game_effects.now = now;
        self.alert_running_effects(now);
        self.active_effects.retain(|_, effect| !effect.is_removed());
    }
}
