//! Operation timer state, its transitions and its service tick

use super::{CombatService, OverlayUpdate};
use crate::state::MutexExt;
use baras_types::InstanceKind;
use chrono::NaiveDateTime;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

// ═══════════════════════════════════════════════════════════════════════════
// Clock
// ═══════════════════════════════════════════════════════════════════════════

/// Longest run a log timestamp may put on the clock: guards against a misdated log.
const MAX_RUN_OFFSET_SECS: u64 = 4 * 3600;

/// Stop the operation timer if the player stays outside the instance this long.
const OP_EXIT_TIMEOUT_SECS: u64 = 600;

/// The moment a transition happens: a monotonic instant for the running clock, and the
/// local wall time that game-log timestamps (local, naive) are measured against.
#[derive(Debug, Clone, Copy)]
pub struct Now {
    pub instant: Instant,
    pub wall: NaiveDateTime,
}

impl Now {
    pub fn current() -> Self {
        Self {
            instant: Instant::now(),
            wall: chrono::Local::now().naive_local(),
        }
    }

    /// Whole seconds from a game-log timestamp to now (0 for a future one)
    fn secs_since(self, at: NaiveDateTime) -> u64 {
        self.wall.signed_duration_since(at).num_seconds().max(0) as u64
    }

    /// `secs_since`, capped at a run's length
    fn run_secs_since(self, at: NaiveDateTime) -> u64 {
        self.secs_since(at).min(MAX_RUN_OFFSET_SECS)
    }

    fn secs_after(self, earlier: Instant) -> u64 {
        self.instant.saturating_duration_since(earlier).as_secs()
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Operation Timer State
// ═══════════════════════════════════════════════════════════════════════════

/// Persistent timer state that tracks an entire operation run.
/// Lives in the service layer, independent of overlay visibility.
#[derive(Debug, Default)]
pub struct OperationTimerState {
    /// When the timer was last started (None = stopped/not started)
    started_at: Option<Instant>,
    /// Accumulated seconds from previous start/stop cycles
    accumulated_secs: u64,
    /// Whether the user manually stopped: blocks automatic starts until a start, a reset or
    /// another instance
    manually_stopped: bool,
    /// Current operation name (from AreaEntered signal)
    operation_name: Option<String>,
    /// The operation or flashpoint instance last entered: (area_id, difficulty_id). Entering
    /// another one ends a running operation clock and clears a manual pause.
    instance: Option<(i64, i64)>,
    /// Set when the player leaves the operation area while the timer runs:
    /// (exit moment, elapsed seconds at exit). If the same instance isn't
    /// re-entered within the timeout, the timer stops retroactively at the
    /// exit snapshot.
    exited_at: Option<(Instant, u64)>,
}

impl OperationTimerState {
    /// Total elapsed seconds including the current running segment
    pub fn elapsed_secs(&self, now: Now) -> u64 {
        self.accumulated_secs + self.started_at.map_or(0, |s| now.secs_after(s))
    }

    pub fn is_running(&self) -> bool {
        self.started_at.is_some()
    }

    pub fn to_overlay_data(&self, now: Now) -> baras_overlay::OperationTimerData {
        baras_overlay::OperationTimerData {
            elapsed_secs: self.elapsed_secs(now),
            is_running: self.is_running(),
            operation_name: self.operation_name.clone(),
        }
    }

    // ─── Building blocks ─────────────────────────────────────────────────────

    fn start(&mut self, now: Now) {
        if self.started_at.is_none() {
            self.started_at = Some(now.instant);
        }
        self.exited_at = None;
    }

    /// Start with `pre_secs` already on the clock
    fn start_with_offset(&mut self, pre_secs: u64, now: Now) {
        self.accumulated_secs = pre_secs;
        self.started_at = Some(now.instant);
        self.exited_at = None;
    }

    /// Stop, keeping the elapsed time; automatic starts stay allowed
    fn stop_auto(&mut self, now: Now) {
        if let Some(started) = self.started_at.take() {
            self.accumulated_secs += now.secs_after(started);
        }
    }

    /// Snapshot the elapsed time when the player leaves the operation with the clock running,
    /// so the exit timeout can stop it retroactively at the exit
    fn mark_exited(&mut self, now: Now) {
        if self.started_at.is_some() && self.exited_at.is_none() {
            self.exited_at = Some((now.instant, self.elapsed_secs(now)));
        }
    }

    // ─── Transitions: each returns whether a tick is needed ──────────────────

    /// Start button or hotkey
    pub(super) fn manual_start(&mut self, now: Now) -> bool {
        self.manually_stopped = false;
        self.start(now);
        true
    }

    /// Stop button or hotkey: pauses and blocks automatic starts
    pub(super) fn manual_stop(&mut self, now: Now) -> bool {
        self.stop_auto(now);
        self.manually_stopped = true;
        true
    }

    /// Reset button, and a historical open: clears the clock (the operation name and
    /// instance stay, both are set again on every instance entry)
    pub(super) fn reset(&mut self) -> bool {
        self.started_at = None;
        self.accumulated_secs = 0;
        self.manually_stopped = false;
        self.exited_at = None;
        true
    }

    /// Entering or leaving an instance. Flashpoints and PvP time the whole visit; operations
    /// only name and track their instance here, the clock starts on the start region or first
    /// boss pull and stops on the final kill or the exit timeout.
    pub(super) fn on_area_kind_changed(
        &mut self,
        prev: InstanceKind,
        new: InstanceKind,
        area_id: i64,
        difficulty_id: i64,
        name: String,
        now: Now,
    ) -> bool {
        let timed_visit = |k| matches!(k, InstanceKind::Flashpoint | InstanceKind::Pvp);
        let mut tick = false;
        if new != InstanceKind::OpenWorld {
            let instance = (area_id, difficulty_id);
            if new == InstanceKind::Operation {
                // Joining a different instance (other operation and/or difficulty) ends the run
                if self.is_running() && self.instance.is_some_and(|i| i != instance) {
                    self.stop_auto(now);
                    tick = true;
                }
                self.exited_at = None;
            }
            if matches!(new, InstanceKind::Operation | InstanceKind::Flashpoint) {
                // A manual pause holds within its instance
                if self.instance != Some(instance) {
                    self.manually_stopped = false;
                }
                self.instance = Some(instance);
            }
            // Out in the open world the name stays: the overlay still shows whose run it was
            self.operation_name = Some(name);
            // A flashpoint paused by hand stays paused on re-entry; other visits run from zero
            if new == InstanceKind::Pvp || (new == InstanceKind::Flashpoint && !self.manually_stopped) {
                self.reset();
            }
        }
        if prev == InstanceKind::Operation && new != InstanceKind::Operation {
            self.mark_exited(now);
        }
        if timed_visit(prev) && !timed_visit(new) {
            self.stop_auto(now);
            tick = true;
        }
        if timed_visit(new) && !self.is_running() && !self.manually_stopped {
            self.start(now);
            tick = true;
        }
        tick
    }

    /// Start region crossing or first boss pull: start from zero unless running or paused
    /// by hand (zeroes time kept from a previous run's final kill)
    pub(super) fn auto_start(&mut self, now: Now) -> bool {
        if self.is_running() || self.manually_stopped {
            return false;
        }
        self.reset();
        self.start(now);
        true
    }

    /// The final boss died. `ended_at` is the game time of the kill: the signal comes later
    /// (combat-exit grace, a zone-out), so that lag is taken off the clock.
    pub(super) fn on_final_kill(&mut self, kind: InstanceKind, ended_at: NaiveDateTime, now: Now) -> bool {
        if !matches!(kind, InstanceKind::Operation | InstanceKind::Flashpoint) {
            return false;
        }
        if let Some(started) = self.started_at.take() {
            let raw = now.secs_after(started);
            self.accumulated_secs += raw.saturating_sub(now.secs_since(ended_at));
        }
        true
    }

    /// The group reset the operation: the running clock belongs to the abandoned instance.
    /// Restart it from the new instance's start line, or zero it until that (or the first
    /// boss pull).
    pub(super) fn on_instance_reset(
        &mut self,
        kind: InstanceKind,
        run_started: Option<NaiveDateTime>,
        now: Now,
    ) -> bool {
        if kind != InstanceKind::Operation || !self.is_running() {
            return false;
        }
        self.reset();
        if let Some(at) = run_started {
            self.start_with_offset(now.run_secs_since(at), now);
        }
        true
    }

    /// After a restart mid-run: put the run so far on a stopped clock, unless paused by hand
    pub(super) fn backfill(&mut self, run_started: NaiveDateTime, now: Now) -> bool {
        if self.is_running() || self.manually_stopped {
            return false;
        }
        self.start_with_offset(now.run_secs_since(run_started), now);
        true
    }

    /// Once a second: a running clock ticks; one left outside the operation past the timeout
    /// stops at the exit moment
    pub(super) fn tick(&mut self, now: Now) -> bool {
        if let Some((exit_time, elapsed_at_exit)) = self.exited_at
            && self.started_at.is_some()
            && now.secs_after(exit_time) >= OP_EXIT_TIMEOUT_SECS
        {
            self.started_at = None;
            self.accumulated_secs = elapsed_at_exit;
            self.exited_at = None;
            return true;
        }
        self.is_running()
    }
}

/// Send the clock to the session box and the overlays: the one way a tick goes out
pub(super) fn emit_tick(
    timer: &Mutex<OperationTimerState>,
    app_handle: &AppHandle,
    overlay_tx: &mpsc::Sender<OverlayUpdate>,
) {
    let data = timer.locked().to_overlay_data(Now::current());
    let _ = app_handle.emit(
        "operation-timer-tick",
        serde_json::json!({
            "elapsed_secs": data.elapsed_secs,
            "is_running": data.is_running,
            "operation_name": data.operation_name,
        }),
    );
    let _ = overlay_tx.try_send(OverlayUpdate::OperationTimerUpdated(data));
}

impl CombatService {
    pub(super) fn emit_operation_timer_tick(&self) {
        emit_tick(&self.shared.operation_timer, &self.app_handle, &self.overlay_tx);
    }
}

#[cfg(test)]
#[path = "operation_timer_tests.rs"]
mod tests;
