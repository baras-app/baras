//! When the pull starts and ends, and how it ended

mod outcome;
mod pve;
mod pvp;
mod tick;
#[cfg(test)]
mod tick_tests;

use chrono::NaiveDateTime;

use crate::combat_log::CombatEvent;
use crate::encounter::{CombatEncounter, identification, metrics, roster};
use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

pub(crate) use outcome::{determine_success, is_likely_wipe, revoke_victory_on_wipe, victory_trigger_armed};
pub(crate) use pve::advance_combat_state;
pub(crate) use tick::tick_combat_state;

/// Timeout in seconds before combat ends due to inactivity.
const COMBAT_TIMEOUT_SECONDS: i64 = 60;

/// Grace period for boss encounters before finalizing combat end (seconds).
/// Allows merging fake combat splits (e.g., loot chest "enemies", Kephess SM walker).
const BOSS_COMBAT_EXIT_GRACE_SECS: i64 = 3;

/// Grace period for non-boss encounters before finalizing combat end (seconds).
const TRASH_COMBAT_EXIT_GRACE_SECS: i64 = 1;

/// Soft-timeout for wipe detection after local player receives revive immunity (seconds).
/// If local player receives RECENTLY_REVIVED during a boss encounter and kill targets
/// aren't dead after this timeout, mark the encounter as a wipe and end it.
const REVIVE_IMMUNITY_WIPE_TIMEOUT_SECS: i64 = 5;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum EncounterState {
    #[default]
    NotStarted,
    InCombat,
    PostCombat {
        exit_time: NaiveDateTime,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Lifecycle {
    pub state: EncounterState,
    /// When combat started
    pub enter_combat_time: Option<NaiveDateTime>,
    /// When combat ended
    pub exit_combat_time: Option<NaiveDateTime>,
    /// Last combat activity timestamp
    pub last_damage_time: Option<NaiveDateTime>,
    /// Elapsed combat time in seconds
    pub combat_time_secs: f32,
    /// How the pull ended, once it has. Part of the kill or wipe verdict.
    pub ended: Option<EndReason>,
    /// Whether the boss's victory trigger has fired. Decides success; for
    /// `hold_combat_until_victory` bosses it also lets ExitCombat end the pull.
    pub victory_triggered: bool,
    /// Timestamp when the victory trigger fired (used as encounter end time)
    pub victory_triggered_at: Option<NaiveDateTime>,
    /// Most recent ExitCombat timestamp (warzones only). Warzone matches never
    /// split on ExitCombat; when the player zones out, the encounter end is
    /// backdated to the final ExitCombat seen.
    pub last_exit_combat_time: Option<NaiveDateTime>,
    /// The combat exit that opened this pull's grace window. Stays set when an
    /// EnterCombat inside the window restores combat (a fake split: loot chest
    /// "enemies", Kephess SM walker), so a second exit inside it ends the pull.
    pub grace_exit: Option<NaiveDateTime>,
    /// Dummy parses only: local player's last damage after ExitCombat (grace window).
    /// Extends the end so duration/APM match Parsely (EnterCombat → last damage).
    pub grace_damage_end: Option<NaiveDateTime>,
}

impl Lifecycle {
    pub fn is_active(&self) -> bool {
        matches!(self.state, EncounterState::InCombat | EncounterState::PostCombat { .. })
    }

    /// The way the pull ended makes it a wipe, whatever the roster says
    pub(crate) fn ended_as_wipe(&self) -> bool {
        match self.ended {
            Some(EndReason::ReviveTimeout | EndReason::Repull) => true,
            // Leaving mid-fight is a wipe unless the victory trigger already fired
            Some(EndReason::ZoneOut) => !self.victory_triggered,
            _ => false,
        }
    }

    // ─── Combat time ────────────────────────────────────────────────────────

    /// Seconds since combat started at `timestamp` (0 before EnterCombat).
    pub fn combat_secs_at(&self, timestamp: NaiveDateTime) -> f32 {
        self.enter_combat_time
            .map(|start| (timestamp - start).num_milliseconds().max(0) as f32 / 1000.0)
            .unwrap_or(0.0)
    }

    /// Compute the `combat_time_secs` value to store for a given event timestamp.
    ///
    /// Once combat has ended (either via kill-target death, victory trigger, wipe, or
    /// timeout), the value is capped at `effective_end_time()` so that grace-period
    /// events accumulated after the exit do not inflate `MAX(combat_time_secs)` beyond
    /// the actual encounter end.  Without this cap the query layer derives an inflated
    /// duration (e.g. 6:21 instead of 6:17), skewing DPS/HPS denominators and the
    /// timeline scrubber end position.
    ///
    /// While combat is still active (`effective_end_time()` is `None`) the raw elapsed
    /// time is returned unchanged.
    ///
    /// Returns `None` when combat has not yet started (`enter_combat_time` is unset).
    pub fn compute_combat_time_secs(&self, event_timestamp: NaiveDateTime) -> Option<f32> {
        self.enter_combat_time.map(|start| {
            // Cap at the effective end time when set so grace-period events don't
            // extend the duration seen by the query layer.
            let effective_ts = self
                .effective_end_time()
                .map(|end| event_timestamp.min(end))
                .unwrap_or(event_timestamp);
            (effective_ts - start).num_milliseconds() as f32 / 1000.0
        })
    }

    /// Update combat time and return (old_time, new_time) for threshold checking
    pub(crate) fn update_combat_time(&mut self, current_timestamp: NaiveDateTime) -> (f32, f32) {
        let old_time = self.combat_time_secs;
        if let Some(start) = self.enter_combat_time {
            let duration = current_timestamp - start;
            self.combat_time_secs = duration.num_milliseconds() as f32 / 1000.0;
        }
        (old_time, self.combat_time_secs)
    }

    // ─── Duration ───────────────────────────────────────────────────────────

    /// Get the effective end time of the encounter.
    /// For victory-trigger encounters, this is when the victory trigger fired.
    /// Otherwise, it's the exit_combat_time, extended on dummy parses to the
    /// local player's last grace-window damage.
    pub(crate) fn effective_end_time(&self) -> Option<NaiveDateTime> {
        // Victory trigger time takes precedence (that's when the boss actually died)
        self.victory_triggered_at.or_else(|| {
            self.exit_combat_time
                .map(|exit| self.grace_damage_end.map_or(exit, |d| d.max(exit)))
        })
    }

    /// Get combat duration in milliseconds
    ///
    /// For completed encounters, uses the effective end time.
    /// For in-progress encounters, uses the provided `current_time`
    /// (interpolated game time) instead of the system clock to avoid
    /// clock skew between SWTOR's timestamps and the OS clock.
    pub(crate) fn duration_ms(&self, current_time: Option<chrono::NaiveDateTime>) -> Option<i64> {
        use chrono::TimeDelta;

        let enter = self.enter_combat_time?;
        let terminal = self
            .effective_end_time()
            .or(current_time)
            .unwrap_or_else(|| chrono::offset::Local::now().naive_local());

        let mut duration = terminal.signed_duration_since(enter);

        // Handle midnight crossing
        if duration.num_milliseconds().is_negative() {
            duration = duration.checked_add(&TimeDelta::days(1))?;
        }

        Some(duration.num_milliseconds())
    }

    /// Get combat duration in seconds (truncated)
    pub fn duration_seconds(&self, current_time: Option<chrono::NaiveDateTime>) -> Option<i64> {
        Some(self.duration_ms(current_time)? / 1000)
    }
}

/// Start the pull on `event`, which becomes its first accumulated event
fn start_combat(enc: &mut CombatEncounter, event: &CombatEvent, local_player_id: i64) {
    enc.lifecycle.state = EncounterState::InCombat;
    enc.lifecycle.enter_combat_time = Some(event.timestamp);
    roster::track_event_entities(enc, event);
    metrics::accumulate_data(enc, event, local_player_id);
}

// ─── Time rules, shared by the event path and the wall-clock tick ───────────

/// Whether `now` is still inside the grace window of this pull's combat exit
fn within_grace_window(enc: &CombatEncounter, now: NaiveDateTime) -> bool {
    let Some(exit_time) = enc.lifecycle.grace_exit else {
        return false;
    };
    let grace_secs = if enc.active_boss_idx().is_some() {
        BOSS_COMBAT_EXIT_GRACE_SECS
    } else {
        TRASH_COMBAT_EXIT_GRACE_SECS
    };
    now.signed_duration_since(exit_time).num_seconds() <= grace_secs
}

/// A pull in combat that time has ended by `now`: when it ended and why.
fn due_timeout(enc: &CombatEncounter, now: NaiveDateTime) -> Option<(NaiveDateTime, EndReason)> {
    let secs_since = |t: NaiveDateTime| now.signed_duration_since(t).num_seconds();

    // No damage for a minute. Bosses that hold combat until victory have long
    // quiet phases (e.g. Coratanni) and never time out.
    if let Some(last_activity) = enc.lifecycle.last_damage_time
        && !enc.ident.holds_until_victory()
        && secs_since(last_activity) >= COMBAT_TIMEOUT_SECONDS
    {
        return Some((last_activity, EndReason::Timeout));
    }

    // The local player took a medcenter revive. Trash always ends there. A boss
    // pull ends if kill targets are alive, or if it holds combat until a victory
    // that has not come: reviving at the medcenter can then only mean a wipe.
    if let Some(revive_time) = enc.revives.immunity_time
        && secs_since(revive_time) >= REVIVE_IMMUNITY_WIPE_TIMEOUT_SECS
        && (enc.active_boss_idx().is_none()
            || is_likely_wipe(enc)
            || (enc.ident.holds_until_victory() && !enc.lifecycle.victory_triggered))
    {
        return Some((revive_time, EndReason::ReviveTimeout));
    }

    None
}

/// Why a pull ended. `determine_success` reads it for the kill or wipe verdict.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EndReason {
    /// ExitCombat, kill targets dead or a raid wipe: the encounter state decides
    Exit,
    /// No damage for `COMBAT_TIMEOUT_SECONDS`
    Timeout,
    /// Local player took a medcenter revive and the fight did not go on
    ReviveTimeout,
    /// Local player entered combat again after a medcenter revive
    Repull,
    /// The boss reset and was pulled again without a wipe
    Reset,
    /// A boss engaged while the raid was still on the pack before it
    PulledDuringTrash,
    /// Local player left the area
    ZoneOut,
    /// The log stopped mid-fight (client quit, crash)
    LogEnd,
    /// Warzone match or arena round, with the result the PvP rules worked out
    Pvp { success: bool },
}

/// End the current pull at `exit_time`: leave combat unless a grace window
/// already did, emit `CombatEnded` and make a fresh encounter current.
/// Returns the new encounter's id.
fn end_combat(
    cache: &mut SessionCache,
    signals: &mut Vec<GameSignal>,
    exit_time: NaiveDateTime,
    reason: EndReason,
) -> u64 {
    let enc = cache.current_encounter_mut();
    enc.lifecycle.ended = Some(reason);
    if reason == EndReason::PulledDuringTrash {
        identification::demote_to_trash(enc);
    }
    if !matches!(enc.lifecycle.state, EncounterState::PostCombat { .. }) {
        exit_combat(enc, exit_time);
    }

    // The demoted trash fight keeps its own verdict in the summary, but the
    // signal must not report a kill: handlers saw a boss detected in this pull.
    let success = reason != EndReason::PulledDuringTrash && determine_success(enc);
    signals.push(GameSignal::CombatEnded {
        timestamp: exit_time,
        end_time: enc.lifecycle.effective_end_time().unwrap_or(exit_time),
        encounter_id: enc.id,
        success,
    });
    cache.push_new_encounter()
}

/// Force-end a pull still in combat once no more events can arrive, at the
/// last event's time. Returns its `CombatEnded` for the caller to dispatch.
pub fn end_open_combat(cache: &mut SessionCache, exit_time: NaiveDateTime) -> Option<GameSignal> {
    if cache.current_encounter().lifecycle.state != EncounterState::InCombat {
        return None;
    }
    let mut signals = Vec::new();
    end_combat(cache, &mut signals, exit_time, EndReason::LogEnd);
    signals.pop()
}

/// Leave combat at `exit_time` without ending the pull yet: an EnterCombat
/// inside the grace window restores it, otherwise the window running out ends it.
fn open_grace_window(enc: &mut CombatEncounter, exit_time: NaiveDateTime) {
    enc.lifecycle.grace_exit = Some(exit_time);
    exit_combat(enc, exit_time);
}

/// Leave combat at `exit_time` and close the challenge windows.
fn exit_combat(enc: &mut CombatEncounter, exit_time: NaiveDateTime) {
    enc.lifecycle.exit_combat_time = Some(exit_time);
    enc.lifecycle.state = EncounterState::PostCombat { exit_time };
    let duration = enc.lifecycle.duration_seconds(None).unwrap_or(0) as f32;
    enc.challenges.finalize(exit_time, duration);
}
