use chrono::NaiveDateTime;

use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

use super::{
    BOSS_COMBAT_EXIT_GRACE_SECS, COMBAT_TIMEOUT_SECONDS, EncounterState, REVIVE_IMMUNITY_WIPE_TIMEOUT_SECS,
    TRASH_COMBAT_EXIT_GRACE_SECS, determine_success, is_likely_wipe,
};

/// Tick the combat state machine using wall-clock time.
///
/// This provides a fallback timeout when the event stream stops (e.g., player dies
/// and revives but no new combat events arrive). Called periodically from the tail loop.
///
/// Returns CombatEnded signal if combat times out due to inactivity.
/// Also handles grace window expiration for combat exit.
///
/// `now` should be the interpolated game time (game-clock anchored to
/// monotonic `Instant`). This avoids comparing the system clock against
/// SWTOR's game timestamps, which can differ by tens of seconds on
/// machines with clock skew.
pub fn tick_combat_state(cache: &mut SessionCache, now: NaiveDateTime) -> Vec<GameSignal> {
    let mut signals = Vec::new();

    let current_state = cache
        .current_encounter()
        .map(|e| e.lifecycle.state.clone())
        .unwrap_or_default();

    // PvP matches have no wall-clock encounter boundaries (no inactivity
    // timeout, no revive splits) — warzones end on zone-out, arena rounds
    // end on the round-end heal burst. See `pvp_combat_state`.
    if matches!(current_state, EncounterState::InCombat) && cache.current_encounter().is_some_and(|e| e.is_pvp()) {
        return signals;
    }

    // Check for OOC revive (wall-clock fallback for when no new events arrive after the revive)
    // Start a grace window so trailing death events can still arrive and inform wipe classification
    if let Some(enc) = cache.current_encounter()
        && enc.lifecycle.state == EncounterState::InCombat
        && let Some(revive_time) = enc.revives.ooc_revive_time
        && cache.last_combat_exit_time.is_none()
    {
        tracing::info!(
            "[ENCOUNTER] OOC revive in tick at {}, starting grace window for encounter {}",
            revive_time,
            enc.id
        );

        if let Some(enc) = cache.current_encounter_mut() {
            enc.lifecycle.exit_combat_time = Some(revive_time);
            enc.lifecycle.state = EncounterState::PostCombat { exit_time: revive_time };
            let duration = enc.lifecycle.duration_seconds(None).unwrap_or(0) as f32;
            enc.challenges.finalize(revive_time, duration);
        }

        cache.last_combat_exit_time = Some(revive_time);
        // Don't emit CombatEnded yet — grace window will finalize
        // (handled by the existing grace window expiration logic below)
    }

    // Check for revive immunity soft-timeout
    // If local player received RECENTLY_REVIVED and timeout has elapsed, end the encounter.
    // For boss encounters: only end if kill targets aren't dead (is_likely_wipe)
    // For trash encounters: always end after timeout (player died and revived = fight over for them)
    if let Some(enc) = cache.current_encounter()
        && enc.lifecycle.state == EncounterState::InCombat
        && let Some(revive_time) = enc.revives.immunity_time
    {
        let elapsed = now.signed_duration_since(revive_time).num_seconds();
        if elapsed >= REVIVE_IMMUNITY_WIPE_TIMEOUT_SECS {
            let is_boss_encounter = enc.active_boss_idx().is_some();
            // For boss encounters, check if kill targets are still alive (wipe)
            // For trash encounters, always end (no kill targets to check)
            let should_end = if is_boss_encounter {
                is_likely_wipe(enc)
            } else {
                true // Always end trash encounters after revive timeout
            };

            if should_end {
                let encounter_id = enc.id;

                tracing::info!(
                    "[ENCOUNTER] Revive immunity soft-timeout at {}, ending encounter {} (wipe, is_boss: {})",
                    now,
                    encounter_id,
                    is_boss_encounter
                );

                // End encounter and mark as wipe
                if let Some(enc) = cache.current_encounter_mut() {
                    enc.roster.all_players_dead = true; // Force wipe flag
                    enc.lifecycle.exit_combat_time = Some(revive_time);
                    enc.lifecycle.state = EncounterState::PostCombat { exit_time: revive_time };
                    let duration = enc.lifecycle.duration_seconds(None).unwrap_or(0) as f32;
                    enc.challenges.finalize(revive_time, duration);
                }

                cache.last_combat_exit_time = None;
                signals.push(GameSignal::CombatEnded {
                    timestamp: revive_time,
                    encounter_id,
                    success: false,
                });
                cache.push_new_encounter();

                return signals;
            }
        }
    }

    // Check for grace window expiration
    if let Some(exit_time) = cache.last_combat_exit_time {
        let grace_secs = if cache.current_encounter().is_some_and(|e| e.active_boss_idx().is_some()) {
            BOSS_COMBAT_EXIT_GRACE_SECS
        } else {
            TRASH_COMBAT_EXIT_GRACE_SECS
        };

        let elapsed = now.signed_duration_since(exit_time).num_seconds();
        if elapsed > grace_secs {
            match current_state {
                EncounterState::PostCombat { .. } => {
                    // Grace expired while in PostCombat - finalize the encounter
                    let encounter_id = cache.current_encounter().map(|e| e.id).unwrap_or(0);
                    let success = cache.current_encounter().map(determine_success).unwrap_or(false);
                    signals.push(GameSignal::CombatEnded {
                        timestamp: exit_time,
                        encounter_id,
                        success,
                    });

                    cache.last_combat_exit_time = None;
                    cache.push_new_encounter();
                }
                EncounterState::InCombat => {
                    // Grace expired while back in InCombat - Kephess case
                    // The fake exit was corrected, just clear the grace window
                    cache.last_combat_exit_time = None;
                }
                _ => {
                    cache.last_combat_exit_time = None;
                }
            }
            return signals;
        }
    }

    // Only check combat timeout during active combat
    if !matches!(current_state, EncounterState::InCombat) {
        return signals;
    }

    // Check wall-clock timeout
    // Skip timeout for victory-trigger encounters (e.g., Coratanni has long phases with no activity)
    let holds_until_victory = cache
        .current_encounter()
        .is_some_and(|enc| enc.ident.holds_until_victory());

    if !holds_until_victory
        && let Some(enc) = cache.current_encounter()
        && let Some(last_activity) = enc.lifecycle.last_damage_time
    {
        let elapsed = now.signed_duration_since(last_activity).num_seconds();
        if elapsed >= COMBAT_TIMEOUT_SECONDS {
            let encounter_id = enc.id;

            // End combat at last_activity_time (same as event-driven timeout)
            if let Some(enc) = cache.current_encounter_mut() {
                enc.lifecycle.exit_combat_time = Some(last_activity);
                enc.lifecycle.state = EncounterState::PostCombat {
                    exit_time: last_activity,
                };
                let duration = enc.lifecycle.duration_seconds(None).unwrap_or(0) as f32;
                enc.challenges.finalize(last_activity, duration);
            }

            let success = cache.current_encounter().map(determine_success).unwrap_or(false);

            cache.last_combat_exit_time = None;
            cache.push_new_encounter();

            return vec![GameSignal::CombatEnded {
                timestamp: last_activity,
                encounter_id,
                success,
            }];
        }
    }

    signals
}
