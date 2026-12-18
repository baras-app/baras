//! What the encounter does in answer to timer events

use chrono::NaiveDateTime;

use crate::signal_processor::GameSignal;
use crate::state::SessionCache;
use crate::timers::TimerEvents;

use super::check_shield_triggers;
use super::counter::{check_counter_signal_triggers, check_counter_timer_triggers};
use super::phase::{check_entity_phase_transitions, check_timer_phase_transitions};

/// Apply one round of timer events (started, expired, canceled) to the boss
/// shields, counters and phases, and let counters and phases settle on each
/// other. Returns the timer signals and everything they caused, for the
/// caller to dispatch: sent back to the timers, they may produce the next round.
pub fn react_to_timer_events(
    cache: &mut SessionCache,
    events: &TimerEvents,
    timestamp: NaiveDateTime,
) -> Vec<GameSignal> {
    let (expired_ids, started_ids, canceled_ids) = (&events.expired, &events.started, &events.canceled);
    let mut new_signals = Vec::new();

    // Timer signals, so shields with a timer start or end trigger can react
    for id in started_ids {
        new_signals.push(GameSignal::TimerStarted {
            timer_id: id.clone(),
            timestamp,
        });
    }
    for id in expired_ids {
        new_signals.push(GameSignal::TimerExpired {
            timer_id: id.clone(),
            timestamp,
        });
    }
    for id in canceled_ids {
        new_signals.push(GameSignal::TimerCanceled {
            timer_id: id.clone(),
            timestamp,
        });
    }
    check_shield_triggers(&new_signals, cache);

    new_signals.extend(check_counter_timer_triggers(
        expired_ids,
        started_ids,
        canceled_ids,
        cache,
        timestamp,
    ));
    new_signals.extend(check_timer_phase_transitions(
        expired_ids,
        started_ids,
        canceled_ids,
        cache,
        timestamp,
    ));

    // Counter and phase fixed point, so timer → counter → phase and
    // timer → phase → counter chains resolve. Mirrors the loop in processor.rs,
    // on signals produced by timer events instead of combat events.
    let mut watermark = 0;
    for _ in 0..10 {
        if new_signals.len() == watermark {
            break;
        }
        // Counters need the signals carried in (PhaseChanged and PhaseEndTriggered
        // from the timer phase check, CounterChanged from the timer counter check)
        // and the phase signals added just below. Otherwise reset_on and
        // increment_on with PhaseEntered, PhaseEnded or CounterReaches never fire
        // for timer-driven transitions.
        let iter_start = watermark;
        watermark = new_signals.len();

        // Phase transitions from counter changes (CounterReaches, PhaseEntered,
        // PhaseEnded, EntityDeath, NpcAppears, etc.)
        let slice = &new_signals[iter_start..];
        new_signals.extend(check_entity_phase_transitions(cache, slice, timestamp));

        let counter_slice = &new_signals[iter_start..];
        new_signals.extend(check_counter_signal_triggers(cache, counter_slice, timestamp));
    }

    new_signals
}
