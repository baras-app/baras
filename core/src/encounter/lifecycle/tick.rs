//! Wall-clock fallback for the live app: the event path only runs when a log
//! line arrives, so a quiet log would leave a finished pull open

use chrono::NaiveDateTime;

use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

use super::{EncounterState, EndReason, due_timeout, end_combat, exit_combat, within_grace_window};

/// Apply the time rules of the event path at `now`, called periodically from
/// the tail loop. Returns `CombatEnded` if the pull ended.
///
/// `now` should be the interpolated game time (game-clock anchored to
/// monotonic `Instant`). This avoids comparing the system clock against
/// SWTOR's game timestamps, which can differ by tens of seconds on
/// machines with clock skew.
pub fn tick_combat_state(cache: &mut SessionCache, now: NaiveDateTime) -> Vec<GameSignal> {
    let mut signals = Vec::new();
    let enc = cache.current_encounter();
    let grace_over = cache.last_combat_exit_time.is_some() && !within_grace_window(cache, now);

    match enc.lifecycle.state {
        EncounterState::NotStarted => {}
        // PvP matches have no wall-clock boundaries: warzones end on zone-out,
        // arena rounds on the round-end heal burst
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
                cache.last_combat_exit_time = None;
            } else if let Some(revive_time) = enc.revives.ooc_revive_time
                && cache.last_combat_exit_time.is_none()
            {
                // Out-of-combat revive with no event after it: open a grace window
                // so trailing death events still inform the wipe verdict
                tracing::info!(
                    "[ENCOUNTER] OOC revive in tick at {}, starting grace window for encounter {}",
                    revive_time,
                    enc.id
                );
                exit_combat(cache.current_encounter_mut(), revive_time);
                cache.last_combat_exit_time = Some(revive_time);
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
