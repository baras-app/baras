//! Every cue goes off the bar as shown. Bars in a priority block are silent here; `block_cue` speaks for them.

use baras_types::AlertTrigger;
use chrono::NaiveDateTime;

use super::countdown_turn::CountdownOwner;
use crate::cue::{Cue, FiredAlert};
use crate::encounter::{CombatEncounter, EncounterState};
use crate::timers::{ActiveTimer, TimerKey, TimerManager, TimerMode, TriggerContext};

pub(in crate::timers) struct SpokenNumber {
    pub id: String,
    pub seconds: u8,
    pub voice: String,
}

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
    /// Audio on, shown to the player's role, still running, and not in a block
    pub(in crate::timers) fn speaks(&self) -> bool {
        !self.role_hidden && self.look.audio_enabled && !self.is_dropped() && self.block == 0
    }

    pub(in crate::timers) fn alert_line(&self) -> String {
        format_alert_text(
            self.look.alert_text.as_deref().unwrap_or(&self.look.name),
            self.trigger_context.as_ref(),
        )
    }

    pub(in crate::timers) fn alert(&self, text: String, timestamp: NaiveDateTime) -> FiredAlert {
        FiredAlert {
            id: self.id().to_string(),
            name: self.look.name.clone(),
            text,
            color: Some(self.look.color),
            timestamp,
            alert_text_enabled: false,
            audio_enabled: false,
            audio_file: None,
            icon_ability_id: self.look.icon_ability_id,
            remaining_secs: None,
        }
    }
}

impl TimerManager {
    /// Everything due since the last call. Asking changes no timer: cues are made on ticks and log lines
    pub fn take_cues(&mut self) -> Vec<Cue> {
        self.cues.take()
    }

    /// Off the bars as shown at `now`. A number said here locks its bar (`follow_forecast`)
    pub(in crate::timers) fn cue_running_bars(&mut self, now: NaiveDateTime, encounter: &CombatEncounter) {
        if self.run.active_timers.is_empty() {
            return;
        }
        let sounds = self.offset_sounds(now);
        self.cues.extend(sounds);
        if self.mode == TimerMode::Live && encounter.lifecycle.state == EncounterState::InCombat {
            for number in self.countdowns(now) {
                self.cues.count(number.id, number.seconds, number.voice, now);
            }
        }
    }

    fn countdowns(&mut self, interp_time: NaiveDateTime) -> Vec<SpokenNumber> {
        let mut due: Vec<_> = self
            .run
            .active_timers
            .iter_mut()
            .filter(|(_, timer)| timer.speaks())
            .filter_map(|(key, timer)| {
                let remaining = timer.shown_remaining_secs(interp_time);
                let seconds = timer.cue.countdown_due(timer.look.countdown_start, remaining)?;
                Some((
                    CountdownOwner::Bar(key.clone()),
                    timer.shown_end(),
                    SpokenNumber {
                        id: timer.id().to_string(),
                        seconds,
                        voice: timer.voice().to_string(),
                    },
                ))
            })
            .collect();
        due.extend(self.block_countdowns(interp_time));
        // One countdown at a time. Starting together, a block goes first, then the soonest bar
        due.sort_by_key(|(owner, end, _)| (matches!(owner, CountdownOwner::Bar(_)), *end));
        let mut countdowns = Vec::new();
        for (owner, _, number) in due {
            if self.countdown_turn.admit(&owner, number.seconds, interp_time) {
                countdowns.push(number);
                continue;
            }
            // turned away: it stays out of this run instead of joining in halfway
            match owner {
                CountdownOwner::Bar(key) => {
                    if let Some(timer) = self.run.active_timers.get_mut(&key) {
                        timer.cue.skip_countdown();
                        timer.countdown_skipped = true;
                    }
                }
                CountdownOwner::Block(id) => {
                    if let Some(cue) = self.run.block_cues.iter_mut().find(|c| c.is_block(id)) {
                        cue.skip_countdown();
                    }
                }
            }
        }
        countdowns
    }

    fn offset_sounds(&mut self, interp_time: NaiveDateTime) -> Vec<FiredAlert> {
        let mut alerts: Vec<FiredAlert> = self
            .run
            .active_timers
            .values_mut()
            .filter_map(|timer| {
                let remaining = timer.shown_remaining_secs(interp_time);
                (timer.speaks() && timer.cue.offset_due(timer.look.audio_offset, remaining)).then(|| FiredAlert {
                    audio_enabled: true,
                    audio_file: timer.look.audio_file.clone(),
                    ..timer.alert(format_alert_text(&timer.look.name, None), interp_time)
                })
            })
            .collect();
        alerts.extend(self.block_sounds(interp_time));
        alerts
    }

    /// Carries the definition id, so the alerts overlay replaces the entry in place instead of stacking.
    pub(in crate::timers) fn process_countdown_alerts(&mut self, current_time: NaiveDateTime) {
        for timer in self.run.active_timers.values() {
            // a bar held at "~0" has counted down already: no repeating "(0.0)"
            if timer.role_hidden || timer.is_dropped() || timer.is_held(current_time) {
                continue;
            }
            if timer.look.alert_on != AlertTrigger::Countdown {
                continue;
            }
            let Some(window) = timer.look.alert_countdown_secs.filter(|w| *w > 0.0) else {
                continue;
            };
            let remaining = timer.shown_remaining_secs(current_time);
            if remaining > window {
                continue;
            }
            self.cues.push(FiredAlert {
                alert_text_enabled: true,
                remaining_secs: Some(remaining),
                ..timer.alert(timer.alert_line(), current_time)
            });
        }
    }

    /// Its real expiry stays silent
    pub(in crate::timers) fn cue_shown_bars(&mut self, now: NaiveDateTime) {
        let due: Vec<TimerKey> = self
            .run
            .active_timers
            .iter()
            .filter(|(_, t)| {
                t.shown.is_some() && !t.shown_expiry_fired && !t.role_hidden && !t.is_dropped() && now >= t.shown_end()
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in due {
            let Some(t) = self.run.active_timers.get_mut(&key) else {
                continue;
            };
            let audio = t.zero_plays_audio() && t.block == 0;
            t.shown_expiry_fired = true;
            if audio || t.alerts_on_expire() {
                let alert = FiredAlert {
                    alert_text_enabled: t.alerts_on_expire(),
                    audio_enabled: audio,
                    audio_file: t.look.audio_file.clone(),
                    ..t.alert(t.alert_line(), now)
                };
                self.cues.push(alert);
            }
        }
    }
}
