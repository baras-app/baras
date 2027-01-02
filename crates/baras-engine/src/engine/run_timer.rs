use baras_types::InstanceKind;
use jiff::SignedDuration;
use serde::{Deserialize, Serialize};

use crate::dsl::LoadedBoss;
use crate::game_data::{instance_context, is_pvp_area};
use crate::game_time::GameTime;
use crate::session::Session;
use crate::signal::Signal;

/// Leaving an operation for longer ends its run, at the exit
const EXIT_TIMEOUT: SignedDuration = SignedDuration::from_mins(10);

/// A log silent for longer when it is opened is from another session: its run ended with it
const STALE_AFTER: SignedDuration = SignedDuration::from_hours(4);

/// The clock of an operation, flashpoint or PvP match. An operation runs from its start region, else its first boss pull,
/// to the final kill; the others from their entry, a flashpoint to its final kill and PvP to the exit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunTimer {
    /// None = stopped, or not started
    started_at: Option<GameTime>,
    /// Run before `started_at`
    kept_ms: i64,
    /// By hand: nothing in the log starts it until a start, a reset or another instance
    paused: bool,
    name: Option<String>,
    /// Area and difficulty `name` is of
    place: Option<(i64, i64)>,
    kind: InstanceKind,
    /// Area and difficulty. Entering another one ends an operation's run and a pause
    instance: Option<(i64, i64)>,
    /// Outside the operation since then, with the clock still going
    exited_at: Option<GameTime>,
    /// The last time the raid was outside and came back
    last_exit: Option<GameTime>,
    /// The fight with the final boss, and where it is: a fight whose end only comes with a zone-out ends after the area
    /// changed. Only its kill stops the clock, never trash after a wipe.
    final_boss: Option<(u64, InstanceKind)>,
    /// When the clock left zero
    began_at: Option<GameTime>,
    past: Vec<Run>,
}

/// An operation or flashpoint, up to its final kill or to where the group left it
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub area_id: i64,
    pub difficulty_id: i64,
    /// From the definitions, else in the game's language
    pub name: String,
    pub started_at: GameTime,
    pub ended_at: GameTime,
    /// Without pauses
    pub duration_ms: i64,
}

impl Default for RunTimer {
    fn default() -> Self {
        Self {
            started_at: None,
            kept_ms: 0,
            paused: false,
            name: None,
            place: None,
            kind: InstanceKind::OpenWorld,
            instance: None,
            exited_at: None,
            last_exit: None,
            final_boss: None,
            began_at: None,
            past: Vec::new(),
        }
    }
}

impl RunTimer {
    pub fn elapsed_ms(&self, now: GameTime) -> i64 {
        let running = self.started_at.map_or(0, |at| now.millis_since(at).max(0));
        self.kept_ms + running
    }

    pub fn is_running(&self) -> bool {
        self.started_at.is_some()
    }

    /// When the run on the clock began, also after it stopped
    pub fn began_at(&self) -> Option<GameTime> {
        self.began_at
    }

    /// Of the last instance entered, also after leaving it
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Area and difficulty of that instance, 0 for a difficulty the game does not name
    pub fn place(&self) -> Option<(i64, i64)> {
        self.place
    }

    /// The clock still runs, but the group is outside since then. It stops there if they do not come back in time.
    pub fn left_at(&self) -> Option<GameTime> {
        self.exited_at
    }

    /// Of this log and in its order, with the one on the clock as it is at `now`. Not PvP: a match is a fight.
    pub fn runs(&self, now: GameTime) -> impl Iterator<Item = Run> {
        let open = self.is_running().then(|| self.run_until(self.exited_at.unwrap_or(now)));
        self.past.iter().cloned().chain(open.flatten())
    }

    // ─── By hand ─────────────────────────────────────────────────────────────

    /// Goes on from where it stopped
    pub fn start(&mut self, now: GameTime) {
        self.paused = false;
        self.run_from(now);
    }

    /// Nothing in the log starts it again before `start`, `reset` or another instance
    pub fn pause(&mut self, now: GameTime) {
        self.stop(now);
        self.paused = true;
    }

    /// Back to zero and stopped
    pub fn reset(&mut self) {
        self.started_at = None;
        self.kept_ms = 0;
        self.paused = false;
        self.exited_at = None;
        self.last_exit = None;
        self.began_at = None;
    }

    // ─── By the log ──────────────────────────────────────────────────────────

    fn run_from(&mut self, at: GameTime) {
        self.started_at.get_or_insert(at);
        self.began_at.get_or_insert(at);
        self.exited_at = None;
    }

    fn stop(&mut self, at: GameTime) {
        self.kept_ms = self.elapsed_ms(at);
        self.started_at = None;
        self.exited_at = None;
    }

    fn run_until(&self, end: GameTime) -> Option<Run> {
        let (area_id, difficulty_id) = self.place?;
        let kind = instance_context(area_id, difficulty_id).0;
        matches!(kind, InstanceKind::Operation | InstanceKind::Flashpoint).then_some(Run {
            area_id,
            difficulty_id,
            name: self.name.clone().unwrap_or_default(),
            started_at: self.began_at?,
            ended_at: end,
            duration_ms: self.elapsed_ms(end),
        })
    }

    /// Unlike `stop` the run is over
    fn end(&mut self, at: GameTime) {
        if self.is_running() {
            self.past.extend(self.run_until(at));
        }
        self.stop(at);
    }

    fn restart_from(&mut self, at: GameTime) {
        if !self.is_running() && !self.paused {
            self.reset();
            self.run_from(at);
        }
    }

    pub(super) fn tick(&mut self, now: GameTime) {
        if let Some(exited_at) = self.exited_at
            && now - exited_at >= EXIT_TIMEOUT
        {
            self.end(exited_at);
        }
    }

    /// The log's last line is from `last_line`, and it is `opened_at` now
    pub(super) fn caught_up(&mut self, last_line: GameTime, opened_at: GameTime) {
        self.tick(opened_at);
        if opened_at - last_line >= STALE_AFTER {
            self.end(last_line);
        }
    }

    /// Fight ids start again there
    pub(super) fn into_next_log(self) -> Self {
        Self {
            final_boss: None,
            past: Vec::new(),
            ..self
        }
    }

    /// The timer of the log before goes on, unless it had stopped and this log has a run of its own
    pub(super) fn go_on_from(&mut self, before: RunTimer) {
        if before.is_running() || before.paused || self.began_at.is_none() {
            let own = std::mem::replace(self, before);
            if own.instance.is_some() {
                self.kind = own.kind;
            }
            self.final_boss = own.final_boss;
            self.past = own.past;
        }
    }

    /// `current`: the id of the fight after `signals`
    pub(super) fn on_signals(&mut self, signals: &[Signal], session: &Session, current: u64) {
        for (i, signal) in signals.iter().enumerate() {
            if !matches!(
                signal,
                Signal::AreaEntered { .. }
                    | Signal::BossEncounterDetected { .. }
                    | Signal::CombatEnded { .. }
                    | Signal::OperationTimerStart { .. }
                    | Signal::InstanceReset { .. }
            ) {
                continue;
            }
            self.tick(signal.timestamp());
            self.on_signal(signal, session, fight_at(&signals[i..], current));
        }
    }

    fn on_signal(&mut self, signal: &Signal, session: &Session, fight: u64) {
        match signal {
            Signal::AreaEntered {
                area_id,
                area_name,
                difficulty_id,
                timestamp,
                ..
            } => {
                let instance = (*area_id, difficulty_id.unwrap_or(0));
                let kind = instance_context(instance.0, instance.1).0;
                let prev = std::mem::replace(&mut self.kind, kind);
                if prev != kind {
                    let name = area_display_name(session.boss_definitions(), *area_id, area_name);
                    self.on_area_kind_changed(prev, instance, name, *timestamp);
                }
            }
            Signal::BossEncounterDetected {
                definition_id,
                timestamp,
                ..
            } => {
                let fight = session.fights().find(|f| f.id == fight);
                let is_final = fight.is_some_and(|f| {
                    let mut bosses = f.boss_definitions().iter();
                    bosses.any(|b| b.def.id == *definition_id && b.def.is_final_boss)
                });
                self.final_boss = fight.filter(|_| is_final).map(|f| (f.id, self.kind));
                // Operations without a start region, or with one nobody logged, start on the first pull
                if self.kind == InstanceKind::Operation {
                    let pulled = fight.and_then(|f| f.lifecycle.enter_combat_time);
                    self.restart_from(pulled.unwrap_or(*timestamp));
                }
            }
            Signal::CombatEnded {
                end_time,
                fight_id,
                success: true,
                ..
            } => {
                if let Some((_, kind)) = self.final_boss.take_if(|(id, _)| id == fight_id) {
                    self.on_final_kill(kind, *end_time);
                }
            }
            // The region is only defined where the game times the run
            Signal::OperationTimerStart { timestamp, .. } => self.restart_from(*timestamp),
            // The clock belongs to the abandoned instance
            Signal::InstanceReset { run_started, .. } if self.kind == InstanceKind::Operation && self.is_running() => {
                self.on_instance_reset(*run_started, signal.timestamp());
            }
            _ => {}
        }
    }

    fn on_area_kind_changed(&mut self, prev: InstanceKind, instance: (i64, i64), name: String, at: GameTime) {
        let new = self.kind;
        let timed_visit = |kind| matches!(kind, InstanceKind::Flashpoint | InstanceKind::Pvp);
        if prev == InstanceKind::Operation && self.is_running() {
            self.exited_at.get_or_insert(at);
        }
        if timed_visit(prev) && !timed_visit(new) {
            self.end(at);
        }
        if new != InstanceKind::OpenWorld {
            // A run left behind ended at its exit
            if self.is_running() && (new != InstanceKind::Operation || self.instance.is_some_and(|i| i != instance)) {
                self.end(self.exited_at.unwrap_or(at));
            }
            if let Some(exited_at) = self.exited_at.take() {
                self.last_exit = Some(exited_at);
            }
            if new != InstanceKind::Pvp && self.instance.replace(instance) != Some(instance) {
                self.paused = false;
            }
            // Out in the open world the name stays: it still says whose run it was
            self.name = Some(name);
            self.place = Some(instance);
            // A flashpoint paused by hand stays paused on re-entry; other visits run from zero
            if new == InstanceKind::Pvp || (new == InstanceKind::Flashpoint && !self.paused) {
                self.reset();
            }
        }
        if timed_visit(new) && !self.paused {
            self.run_from(at);
        }
    }

    /// It shows only once the group is in the new instance
    fn on_instance_reset(&mut self, run_started: Option<GameTime>, at: GameTime) {
        self.end(self.last_exit.unwrap_or(at));
        self.reset();
        if let Some(at) = run_started {
            self.run_from(at);
        }
    }

    /// The signal comes later than the kill: after the grace window, or with a zone-out
    fn on_final_kill(&mut self, kind: InstanceKind, ended_at: GameTime) {
        if !matches!(kind, InstanceKind::Operation | InstanceKind::Flashpoint) || !self.is_running() {
            return;
        }
        self.end(ended_at);
    }
}

/// The fight at the first of `signals`: the one they end, else the one after them
fn fight_at(signals: &[Signal], current: u64) -> u64 {
    signals
        .iter()
        .find_map(|signal| match signal {
            Signal::CombatEnded { fight_id, .. } => Some(*fight_id),
            _ => None,
        })
        .unwrap_or(current)
}

/// PvP areas all show as "PvP"
fn area_display_name(bosses: &[LoadedBoss], area_id: i64, logged: &str) -> String {
    if is_pvp_area(area_id) {
        return "PvP".to_string();
    }
    let defined = bosses.iter().find(|boss| boss.area_id == area_id);
    defined
        .map(|boss| boss.area_name.as_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(logged)
        .to_string()
}

#[cfg(test)]
#[path = "run_timer_tests.rs"]
mod tests;
