use baras_types::{AlertMoment, EffectAlert};

use super::countdown::is_near;
use super::fired;
use crate::cue::{Cue, FiredAlert};
use crate::effects::{ActiveEffect, EffectDefinition, EffectTracker, EndCause, Lifecycle};
use crate::game_time::GameTime;

/// Durations are estimates: the game removing an effect this close to its end did not cut it short
const EARLY_SECS: f32 = 1.0;

/// What became of an effect since the last sweep
struct Changes {
    is_over: bool,
    ended: bool,
    is_ready: bool,
    ended_early: bool,
    refreshed: bool,
    /// 0 once it is over, but all charges of an ability that has several
    stacks: u8,
    stacks_before: u8,
}

impl Changes {
    /// `opened_at`: a charge that was back by then says nothing, as an effect that was over
    fn take(effect: &mut ActiveEffect, def: &EffectDefinition, now: GameTime, opened_at: Option<GameTime>) -> Self {
        let base_left = |at| effect.remaining_base_secs(def, at);
        let is_over = effect.is_removed() || base_left(now).is_some_and(|left| left <= 0.0);
        let ended = is_over && !effect.on_end_alert_fired;
        let cause = match effect.lifecycle {
            Lifecycle::Ended(cause) => Some(cause),
            _ => None,
        };
        let left = base_left(match cause {
            Some(EndCause::ByGame(at)) => at,
            _ => now,
        });
        let is_by_game = matches!(cause, Some(EndCause::ByGame(_)));
        // All charges are there once it is over
        let stacks = if is_over && !effect.has_charges() {
            0
        } else {
            effect.stacks
        };
        let charge_back_at = effect.charge_back_at.take();
        let is_old_news = charge_back_at.is_some() && charge_back_at <= opened_at;
        let stacks_seen = std::mem::replace(&mut effect.stacks_seen, stacks);

        effect.on_end_alert_fired |= ended;
        Self {
            is_over,
            ended,
            is_ready: (charge_back_at.is_some() && !is_old_news)
                || (ended && (cause == Some(EndCause::Reset) || left.is_some_and(|left| left <= EARLY_SECS))),
            ended_early: ended && is_by_game && left.is_some_and(|left| left > EARLY_SECS),
            refreshed: std::mem::take(&mut effect.is_refreshed) && !is_over,
            stacks,
            // A discarded effect says nothing more
            stacks_before: if is_old_news || (is_over && !ended) {
                stacks
            } else {
                stacks_seen
            },
        }
    }

    fn include(&self, alert: &EffectAlert) -> bool {
        match alert.on {
            AlertMoment::Start | AlertMoment::Countdown => false,
            AlertMoment::End => self.ended,
            AlertMoment::Ready => self.is_ready,
            AlertMoment::EndedEarly => self.ended_early,
            AlertMoment::Refreshed => self.refreshed,
            AlertMoment::StacksReach => alert.stacks.is_some_and(|n| self.stacks_before < n && self.stacks >= n),
            AlertMoment::StacksBelow => alert.stacks.is_some_and(|n| self.stacks_before >= n && self.stacks < n),
        }
    }
}

impl EffectTracker {
    /// Everything due since the last call. Asking changes no effect: cues are made on ticks and log lines
    pub fn take_cues(&mut self) -> Vec<Cue> {
        self.cues.take()
    }

    /// The one place effects speak, but for their start. Only on ticks: a later line with the same timestamp may
    /// still change the effect
    pub(in crate::effects) fn alert_running_effects(&mut self, now: GameTime) {
        for (key, effect) in self.active_effects.iter_mut() {
            let def = self.definitions.def(key.def);
            let changes = Changes::take(effect, def, now, self.opened_at);
            for (nth, alert) in def.live_alerts.iter().enumerate() {
                let mut may_speak = || {
                    self.players.local_build().meets_all(&alert.conditions)
                        && self.timing.try_alert(*key, nth, alert, now)
                };
                let say = |effect: &ActiveEffect| {
                    let (names, stacks) = (effect.log_names(), effect.stacks);
                    fired(def, alert, effect.is_republic, names, stacks, &effect.display_text, now)
                };
                if alert.on != AlertMoment::Countdown {
                    if changes.include(alert) && may_speak() {
                        self.cues.push_nth(nth, say(effect));
                    }
                    continue;
                }

                let left = effect.remaining_base_secs(def, now);
                let Some(left) = left.filter(|left| !changes.is_over && is_near(alert, *left)) else {
                    continue;
                };
                if effect.cue.len() <= nth {
                    effect.cue.resize(nth + 1, Default::default());
                }
                let Some(due) = effect.cue[nth].due(alert, left, may_speak) else {
                    continue;
                };
                if let (Some(seconds), Some(voice)) = (due.number, &alert.countdown_voice) {
                    self.cues.count(def.id.clone(), seconds, voice.clone(), now);
                }
                // Its text comes again every tick, under the same id
                if due.sound || due.text {
                    let alert = FiredAlert {
                        audio_enabled: due.sound,
                        remaining_secs: Some(left),
                        ..say(effect)
                    };
                    self.cues.push_nth(nth, alert);
                }
            }
        }
    }
}
