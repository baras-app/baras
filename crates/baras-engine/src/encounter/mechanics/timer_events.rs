use chrono::NaiveDateTime;

use crate::encounter::challenges::update_windows;
use crate::session::SessionCache;
use crate::signal::GameSignal;

use super::counter::check_counter_signal_triggers;
use super::phase::{check_entity_phase_transitions, check_time_phase_transitions, check_timer_phase_transitions};
use super::{check_shield_triggers, check_victory_trigger};

/// Timer ids that started, expired or were canceled over a signal or a batch
#[derive(Debug, Default, Clone)]
pub struct TimerEvents {
    pub expired: Vec<String>,
    pub started: Vec<String>,
    pub canceled: Vec<String>,
}

impl TimerEvents {
    pub fn is_empty(&self) -> bool {
        self.expired.is_empty() && self.started.is_empty() && self.canceled.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.expired.clear();
        self.started.clear();
        self.canceled.clear();
    }

    pub(crate) fn drain_from(&mut self, other: &mut Self) {
        self.expired.append(&mut other.expired);
        self.started.append(&mut other.started);
        self.canceled.append(&mut other.canceled);
    }

    pub(crate) fn into_signals(self, timestamp: NaiveDateTime) -> Vec<GameSignal> {
        let started = self.started.into_iter();
        let expired = self.expired.into_iter();
        let canceled = self.canceled.into_iter();
        started
            .map(|timer_id| GameSignal::TimerStarted { timer_id, timestamp })
            .chain(expired.map(|timer_id| GameSignal::TimerExpired { timer_id, timestamp }))
            .chain(canceled.map(|timer_id| GameSignal::TimerCanceled { timer_id, timestamp }))
            .collect()
    }
}

/// Lets counters and phases settle on what the timers did. Returns `signals`, those of the timers, and everything they
/// caused for the caller to dispatch; sent back to the timers, they may produce the next round.
pub fn react_to_timer_events(
    cache: &mut SessionCache,
    mut signals: Vec<GameSignal>,
    timestamp: NaiveDateTime,
) -> Vec<GameSignal> {
    let caused_from = signals.len();
    signals.extend(check_counter_signal_triggers(cache, &signals, timestamp));
    signals.extend(check_timer_phase_transitions(cache, &signals[..caused_from], timestamp));
    settle(cache, &mut signals, caused_from, timestamp);
    signals
}

/// For a moment between two lines: phases that start on combat time, and everything that follows
pub(crate) fn react_to_time(cache: &mut SessionCache, at: NaiveDateTime) -> Vec<GameSignal> {
    let mut signals = check_time_phase_transitions(cache, at);
    if !signals.is_empty() {
        settle(cache, &mut signals, 0, at);
    }
    signals
}

/// Counter/phase fixed point, mirroring the loop in processor.rs, then what waits for all of its signals. Those before
/// `caused_from` have moved counters and phases already; shields still see them, victory never does.
fn settle(cache: &mut SessionCache, new_signals: &mut Vec<GameSignal>, caused_from: usize, timestamp: NaiveDateTime) {
    let mut watermark = caused_from;
    for _ in 0..10 {
        if new_signals.len() == watermark {
            break;
        }
        // Counters need the signals carried in and the phase signals added below, or reset_on/increment_on with
        // PhaseEntered, PhaseEnded or CounterReaches never fire for timer-driven transitions.
        let iter_start = watermark;
        watermark = new_signals.len();

        let slice = &new_signals[iter_start..];
        let phase_signals = check_entity_phase_transitions(cache, slice, timestamp);
        new_signals.extend(phase_signals);

        let counter_slice = &new_signals[iter_start..];
        let counter_signals = check_counter_signal_triggers(cache, counter_slice, timestamp);
        new_signals.extend(counter_signals);
    }
    update_windows(cache, timestamp);
    check_shield_triggers(new_signals, cache);
    check_victory_trigger(None, &new_signals[caused_from..], timestamp, cache);
}
