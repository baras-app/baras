use chrono::NaiveDateTime;

use crate::encounter::matching::trigger_eval;
use crate::encounter::{EncounterState, lifecycle};
use crate::log::CombatEvent;
use crate::session::SessionCache;
use crate::signal::GameSignal;

/// `event` is None for what a timer or combat time caused between two lines
pub fn check_victory_trigger(
    event: Option<&CombatEvent>,
    signals: &[GameSignal],
    at: NaiveDateTime,
    cache: &mut SessionCache,
) {
    let enc = cache.current_encounter();
    if !lifecycle::victory_trigger_armed(enc) {
        return;
    }
    // Some bosses only count as killed just after the exit. A kill that stands is not moved by what follows it: the
    // raid targeting the loot chest fires the trigger again.
    let exit_time = match enc.lifecycle.state {
        EncounterState::PostCombat { exit_time } => Some(exit_time),
        _ => None,
    };
    let in_grace_window = lifecycle::within_grace_window(enc, at);
    if (enc.lifecycle.victory_triggered && (in_grace_window || exit_time.is_some()))
        || (exit_time.is_some() && !in_grace_window)
    {
        return;
    }
    let Some(boss_def) = enc.active_boss_definition() else {
        return;
    };

    let filter_ctx = trigger_eval::FilterContext::of(enc, Some(cache.player.id).filter(|&id| id != 0));

    let trigger_fired = if let Some(ref trigger) = boss_def.victory_trigger {
        match event {
            Some(event) => trigger_eval::check_line_trigger(trigger, event, signals, &filter_ctx),
            None => trigger_eval::check_signal_trigger(trigger, signals, &filter_ctx),
        }
    } else {
        false
    };

    if trigger_fired {
        let enc = cache.current_encounter_mut();
        enc.lifecycle.victory_triggered = true;
        enc.lifecycle.victory_triggered_at = Some(exit_time.unwrap_or(at));
    }
}
