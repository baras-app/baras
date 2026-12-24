//! Wall-clock fallback for the live app: the event path only runs when a line arrives, so a quiet log would leave a
//! finished pull open

use chrono::NaiveDateTime;

use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

use super::{
    EncounterState, EndReason, due_timeout, end_combat, forget_corrected_exit, open_grace_window, within_grace_window,
};

/// `now` is the interpolated game time, never the system clock (it can differ from SWTOR's timestamps by tens of
/// seconds).
pub fn tick_combat_state(cache: &mut SessionCache, now: NaiveDateTime) -> Vec<GameSignal> {
    let mut signals = Vec::new();
    let enc = cache.current_encounter();
    let grace_over = enc.lifecycle.grace_exit.is_some() && !within_grace_window(enc, now);

    match enc.lifecycle.state {
        EncounterState::NotStarted => {}
        // PvP has no wall-clock boundaries: warzones end on zone-out, arena rounds on the round-end heal burst
        EncounterState::InCombat if enc.is_pvp() => {}
        EncounterState::InCombat => {
            if let Some((exit_time, reason)) = due_timeout(enc, now) {
                tracing::info!(
                    "[ENCOUNTER] {:?} in tick at {}, ending encounter {} at {}",
                    reason,
                    now,
                    enc.id,
                    exit_time
                );
                end_combat(cache, &mut signals, exit_time, reason);
            } else if grace_over {
                // A fake exit was corrected by an EnterCombat (Kephess case)
                forget_corrected_exit(cache.current_encounter_mut());
            } else if let Some(revive_time) = enc.revives.ooc_revive_time
                && enc.lifecycle.grace_exit.is_none()
            {
                // Out-of-combat revive with no event after it: open a grace window so trailing deaths still inform
                // the wipe verdict
                tracing::info!(
                    "[ENCOUNTER] OOC revive in tick at {}, starting grace window for encounter {}",
                    revive_time,
                    enc.id
                );
                open_grace_window(cache.current_encounter_mut(), revive_time);
            }
        }
        EncounterState::PostCombat { exit_time } => {
            if grace_over {
                end_combat(cache, &mut signals, exit_time, EndReason::Exit);
            }
        }
    }

    signals
}
