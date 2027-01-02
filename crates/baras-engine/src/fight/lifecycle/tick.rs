//! Wall-clock fallback for the live app: the event path only runs when a line arrives, so a quiet log would leave a
//! finished pull open

use crate::game_time::GameTime;

use crate::session::Session;
use crate::signal::Signal;

use super::{
    EndReason, FightState, due_timeout, end_combat, forget_corrected_exit, open_grace_window, within_grace_window,
};

/// `now` is the interpolated game time, never the system clock (it can differ from SWTOR's timestamps by tens of
/// seconds).
pub fn tick_combat_state(cache: &mut Session, now: GameTime) -> Vec<Signal> {
    let mut signals = Vec::new();
    let enc = cache.current_fight();
    let grace_over = enc.lifecycle.grace_exit.is_some() && !within_grace_window(enc, now);

    match enc.lifecycle.state {
        FightState::NotStarted => {}
        // PvP has no wall-clock boundaries: warzones end on zone-out, arena rounds on the round-end heal burst
        FightState::InCombat if enc.is_pvp() => {}
        FightState::InCombat => {
            if let Some((exit_time, reason)) = due_timeout(enc, now) {
                end_combat(cache, &mut signals, exit_time, reason);
            } else if grace_over {
                // A fake exit was corrected by an EnterCombat (Kephess case)
                forget_corrected_exit(cache.current_fight_mut());
            } else if let Some(revive_time) = enc.revives.ooc_revive_time
                && enc.lifecycle.grace_exit.is_none()
            {
                // Out-of-combat revive with no event after it: open a grace window so trailing deaths still inform
                // the wipe verdict
                tracing::debug!(fight = enc.id, at = %revive_time, "Revived out of combat, waiting for late deaths");
                open_grace_window(cache.current_fight_mut(), revive_time);
            }
        }
        FightState::PostCombat { exit_time } => {
            if grace_over {
                end_combat(cache, &mut signals, exit_time, EndReason::Exit);
            }
        }
    }

    signals
}
