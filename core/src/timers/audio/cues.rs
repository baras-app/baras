//! When a timer speaks or shows an alert: countdown numbers, the sound at its
//! offset or zero, live countdown alerts. Every cue goes off the bar as shown.
//! Bars in a priority block are silent here; `block_cue` speaks for them.

use chrono::NaiveDateTime;

use super::countdown_turn::CountdownOwner;
use crate::timers::{ActiveTimer, Cue, FiredAlert, TimerKey, TimerManager, TriggerContext};

/// Alert text with the trigger's source, target and caster number filled in
pub(in crate::timers) fn format_alert_text(text: &str, ctx: Option<&TriggerContext>) -> String {
    match ctx {
        Some(ctx) => ctx.format(text),
        None => crate::dsl::Placeholders {
            source: Some(""),
            target: Some(""),
            n: Some(""),
            ..Default::default()
        }
        .format(text),
    }
}

impl ActiveTimer {
    /// Whether this bar makes its own sounds: audio on, shown to the player's
    /// role, still running, and not in a block
    pub(in crate::timers) fn speaks(&self) -> bool {
        !self.role_hidden && self.audio_enabled && !self.is_dropped() && self.block == 0
    }

    /// Its alert text (its name without one), filled in from its trigger
    pub(in crate::timers) fn alert_line(&self) -> String {
        format_alert_text(
            self.alert_text.as_deref().unwrap_or(&self.name),
            self.trigger_context.as_ref(),
        )
    }

    /// An alert for this timer that shows and plays nothing yet: callers turn on what applies
    pub(in crate::timers) fn alert(&self, text: String, timestamp: NaiveDateTime) -> FiredAlert {
        FiredAlert {
            id: self.definition_id.clone(),
            name: self.name.clone(),
            text,
            color: Some(self.color),
            timestamp,
            alert_text_enabled: false,
            audio_enabled: false,
            audio_file: None,
            icon_ability_id: self.icon_ability_id,
            remaining_secs: None,
        }
    }
}

impl TimerManager {
    /// Everything to play or show now: the alerts fired since the last call and the
    /// sounds due at their offset, then with `countdowns` the numbers due. Each comes once.
    pub fn take_cues(&mut self, countdowns: bool) -> Vec<Cue> {
        let mut alerts = self.take_fired_alerts();
        let Some(now) = self.interpolated_game_time() else {
            return alerts.into_iter().map(Cue::Alert).collect();
        };
        alerts.extend(self.offset_sounds(now));
        let numbers = if countdowns { self.countdowns(now) } else { Vec::new() };
        numbers.into_iter().chain(alerts.into_iter().map(Cue::Alert)).collect()
    }

    /// The countdown numbers due at `interp_time`, marked as said so they never repeat
    fn countdowns(&mut self, interp_time: NaiveDateTime) -> Vec<Cue> {
        // a bar in a block is silent: its block counts down for it
        let mut due: Vec<_> = self
            .active_timers
            .iter_mut()
            .filter(|(_, timer)| timer.speaks())
            .filter_map(|(key, timer)| {
                let remaining = timer.shown_remaining_secs(interp_time);
                let secs = timer.cue.countdown_due(timer.countdown_start, remaining)?;
                Some((
                    CountdownOwner::Bar(key.clone()),
                    timer.shown_end(),
                    Cue::Countdown {
                        name: timer.name.clone(),
                        seconds: secs,
                        voice: timer.countdown_voice.clone(),
                    },
                ))
            })
            .collect();
        due.extend(self.block_countdowns(interp_time));
        // One countdown at a time. Starting together, a block goes first, then the soonest bar
        due.sort_by_key(|(owner, end, _)| (matches!(owner, CountdownOwner::Bar(_)), *end));
        let mut countdowns = Vec::new();
        for (owner, _, number) in due {
            let Cue::Countdown { seconds, .. } = number else {
                continue;
            };
            if self.countdown_turn.admit(&owner, seconds, interp_time) {
                countdowns.push(number);
                continue;
            }
            // turned away: it stays out of this run instead of joining in halfway
            match owner {
                CountdownOwner::Bar(key) => {
                    if let Some(timer) = self.active_timers.get_mut(&key) {
                        timer.cue.skip_countdown();
                        timer.countdown_skipped = true;
                    }
                }
                CountdownOwner::Block(id) => {
                    if let Some(cue) = self.block_cues.iter_mut().find(|c| c.is_block(id)) {
                        cue.skip_countdown();
                    }
                }
            }
        }
        countdowns
    }

    /// Sounds for timers whose shown remaining time crossed their audio offset
    /// (the early warning before zero), then the blocks' sounds
    fn offset_sounds(&mut self, interp_time: NaiveDateTime) -> Vec<FiredAlert> {
        let mut alerts: Vec<FiredAlert> = self
            .active_timers
            .values_mut()
            .filter_map(|timer| {
                let remaining = timer.shown_remaining_secs(interp_time);
                (timer.speaks() && timer.cue.offset_due(timer.audio_offset, remaining)).then(|| FiredAlert {
                    audio_enabled: true,
                    audio_file: timer.audio_file.clone(),
                    ..timer.alert(format_alert_text(&timer.name, None), interp_time)
                })
            })
            .collect();
        alerts.extend(self.block_sounds(interp_time));
        alerts
    }

    /// A fresh alert each tick for every timer inside its countdown window. It
    /// carries the timer's definition id, so the alerts overlay replaces the
    /// entry in place instead of stacking.
    pub(in crate::timers) fn process_countdown_alerts(&mut self, current_time: NaiveDateTime) {
        for timer in self.active_timers.values() {
            // a bar held at "~0" has counted down already: no repeating "(0.0)"
            if timer.role_hidden || timer.is_dropped() || timer.is_held(current_time) {
                continue;
            }
            let Some(window) = timer.alert_countdown_secs.filter(|w| *w > 0.0) else {
                continue;
            };
            // to the zero of the bar as shown
            let remaining = timer.shown_remaining_secs(current_time);
            if remaining > window {
                continue;
            }
            self.fired_alerts.push(FiredAlert {
                alert_text_enabled: true,
                remaining_secs: Some(remaining),
                ..timer.alert(format!("{} ({:.1})", timer.alert_line(), remaining), current_time)
            });
        }
    }

    /// A shown model-driven bar reached its zero: its expiry cue (sound, alert) plays now, as the player
    /// sees it, and its real expiry stays silent
    pub(in crate::timers) fn cue_shown_bars(&mut self, now: NaiveDateTime) {
        let due: Vec<TimerKey> = self
            .active_timers
            .iter()
            .filter(|(_, t)| {
                t.shown.is_some() && !t.shown_expiry_fired && !t.role_hidden && !t.is_dropped() && now >= t.shown_end()
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in due {
            let Some(t) = self.active_timers.get_mut(&key) else {
                continue;
            };
            // a bar in a block is silent: its block plays the sound
            let audio = t.zero_plays_audio() && t.block == 0;
            t.shown_expiry_fired = true;
            if audio || t.alert_on_expire {
                let alert = FiredAlert {
                    alert_text_enabled: t.alert_on_expire,
                    audio_enabled: audio,
                    audio_file: t.audio_file.clone(),
                    ..t.alert(t.alert_line(), now)
                };
                self.fired_alerts.push(alert);
            }
        }
    }
}
