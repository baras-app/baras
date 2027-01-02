use crate::effects::{EffectTracker, EndCause};
use crate::game_time::GameTime;

/// After the duration timer expires, `refresh_abilities` can still revive the effect for this long: the
/// timer is a heuristic and the in-game buff may outlast it. `EffectRemoved` removes immediately.
const TIMER_EXPIRY_GRACE_MS: i64 = 8000;

impl EffectTracker {
    pub fn tick_at(&mut self, now: GameTime) {
        let (opened_at, session_ended_at) = (self.opened_at, self.session_ended_at);
        for (key, effect) in &mut self.active_effects {
            let def = self.definitions.def(key.def);
            effect.recharge(def, &self.timing, &self.players, now);
            let shown_until = effect.ready_until(def);
            let stale = match shown_until {
                Some(at) => Some(at) <= opened_at,
                None => Some(effect.last_refreshed_at) <= session_ended_at,
            };
            if stale {
                effect.discard();
                continue;
            }
            // Timer expiry is a heuristic: mark timer_expired so refresh_abilities can still revive it,
            // then hard-remove after the grace period.
            if !effect.is_removed()
                && let Some(until) = shown_until.filter(|until| now >= *until)
            {
                effect.mark_timer_expired();
                if (now - until).num_milliseconds() > TIMER_EXPIRY_GRACE_MS {
                    effect.end(EndCause::Expired);
                }
            }
        }

        self.players.game_effects.now = now;
        self.alert_running_effects(now);
        self.active_effects.retain(|_, effect| !effect.is_removed());
    }
}
