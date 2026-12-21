//! Replays the log lines of one encounter through the timers, on the log's own
//! clock, and records every timer run and alert in combat seconds.
//!
//! Timers are scoped to their encounter, so its lines (with the `AreaEntered`
//! line before them, for the area and difficulty) are all the replay needs.

use std::path::Path;
use std::sync::{Arc, Mutex};

use chrono::{Duration, NaiveDateTime};
use encoding_rs::WINDOWS_1252;
use hashbrown::HashMap;
use memchr::memchr_iter;
use memmap2::Mmap;

use baras_types::{
    BoardRow, ReplayAlert, ReplayBoard, ReplayCue, ReplayStateChange, ReplayTimer, ReplayTimerEnd, ReplayTimers,
    TimerDisplay,
};

use super::{Cue, TimerDisplayTarget, TimerKey, TimerManager, TimerPreferences};
use crate::combat_log::LogParser;
use crate::context::ParsingSession;
use crate::dsl::LoadedBoss;
use crate::encounter::{CombatEncounter, EncounterState};
use crate::signal_processor::{GameSignal, SignalHandler};

/// How far the replayed start of the fight may be from the one first parsed
const START_SLACK_MS: i64 = 1000;

/// Longest the clock moves between two looks at the timers, as the live tick does
const STEP_MS: i64 = 100;

/// The lines of a log an encounter was parsed from (1-based, inclusive)
pub struct ReplayLines<'a> {
    pub path: &'a Path,
    pub session_date: NaiveDateTime,
    pub area_entered: Option<u64>,
    pub start: u64,
    pub end: u64,
    /// Lines from here to `start` run through the timers unrecorded, as a live session
    /// reaches a pull: with whatever the fight before and the wait left behind
    pub warm_from: Option<u64>,
    /// When the fight began as first parsed; a replay that begins it elsewhere is dropped
    pub fight_start: Option<NaiveDateTime>,
}

struct OpenTimer {
    index: usize,
    started_at: NaiveDateTime,
    /// The zero as shown
    expires_at: NaiveDateTime,
    /// From here a leaving bar was on time: the shaded window's start, or the forecast without one
    on_time_from: NaiveDateTime,
    /// Held at zero at the last look
    held: bool,
}

/// Why a run left the list: restarted, on time (from the window's start), or canceled early
fn end_reason(restarted: bool, now: NaiveDateTime, on_time_from: NaiveDateTime) -> ReplayTimerEnd {
    match (restarted, now >= on_time_from) {
        (true, _) => ReplayTimerEnd::Restarted,
        (false, true) => ReplayTimerEnd::Expired,
        (false, false) => ReplayTimerEnd::Canceled,
    }
}

/// Phase and counter changes, in the order their signals were evaluated
#[derive(Clone, Default)]
struct StateLog(Arc<Mutex<Vec<(NaiveDateTime, ReplayStateChange)>>>);

impl StateLog {
    fn take(&self) -> Vec<(NaiveDateTime, ReplayStateChange)> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|p| p.into_inner()))
    }
}

impl SignalHandler for StateLog {
    fn handle_signal(&mut self, signal: &GameSignal, _: &CombatEncounter) {
        let (at, counter, id, value) = match signal {
            GameSignal::PhaseChanged {
                new_phase, timestamp, ..
            } => (*timestamp, false, new_phase, 0),
            GameSignal::CounterChanged {
                counter_id,
                new_value,
                timestamp,
                ..
            } => (*timestamp, true, counter_id, *new_value),
            _ => return,
        };
        let change = ReplayStateChange {
            t: 0.0,
            counter,
            id: id.clone(),
            value,
        };
        self.0.lock().unwrap_or_else(|p| p.into_inner()).push((at, change));
    }
}

#[derive(Default)]
struct Recorder {
    /// The fight's enter-combat time and encounter id, once it has started
    fight: Option<(NaiveDateTime, u64)>,
    /// After a warm-up: a fight that began before this is not the one to record
    not_before: Option<NaiveDateTime>,
    open: HashMap<TimerKey, OpenTimer>,
    state: StateLog,
    out: ReplayTimers,
}

impl Recorder {
    fn secs(&self, at: NaiveDateTime) -> f32 {
        self.fight
            .map_or(0.0, |(start, _)| (at - start).num_milliseconds() as f32 / 1000.0)
    }

    fn close(&mut self, timer: OpenTimer, now: NaiveDateTime, restarted: bool) {
        // A timer that ran out was dropped on the first look after it
        // held at zero ("~0"): listed until it left
        let stop = if timer.held { now } else { now.min(timer.expires_at) };
        let stop = self.secs(stop);
        let out = &mut self.out.timers[timer.index];
        out.ended = end_reason(restarted, now, timer.on_time_from);
        out.stop = stop;
    }

    /// Looks at the timers after the clock moved to `now`. False once the
    /// fight is over: nothing after it belongs to the replay.
    fn observe(&mut self, session: &ParsingSession, now: NaiveDateTime) -> bool {
        let (Some(timers), Some(enc)) = (
            session.timer_manager(),
            session.session_cache.as_ref().map(|c| c.current_encounter()),
        ) else {
            return true;
        };
        let changes = self.state.take();
        let mut timers = timers.lock().unwrap_or_else(|p| p.into_inner());
        let removed = timers.take_model_removals();
        let in_combat = matches!(enc.lifecycle.state, EncounterState::InCombat);
        match (self.fight, enc.lifecycle.enter_combat_time) {
            (None, Some(start)) if in_combat && self.not_before.is_none_or(|t| start >= t) => {
                self.fight = Some((start, enc.id))
            }
            // Downtime before the pull is not part of the fight
            (None, _) => {
                timers.take_fired_alerts();
                return true;
            }
            _ => {}
        }
        let over = !in_combat || self.fight.is_some_and(|(_, id)| id != enc.id);

        if let Some((start, _)) = self.fight
            && !over
        {
            // Changes made while the raid waited for the pull are not part of it
            for (at, mut change) in changes.into_iter().filter(|(at, _)| *at >= start) {
                change.t = self.secs(at);
                self.out.state.push(change);
            }
        }

        // Cues are polled as the live service does, off the bar as shown
        for cue in timers.take_cues(false) {
            let Cue::Alert(alert) = cue else {
                continue;
            };
            if over {
                continue;
            }
            if alert.audio_enabled {
                let t = self.secs(now).max(0.0);
                self.out.cues.push(ReplayCue {
                    t,
                    id: alert.id.clone(),
                });
            }
            // A countdown alert repeats every tick: its timer's bar shows the same
            if alert.alert_text_enabled && alert.remaining_secs.is_none() {
                let t = self.secs(alert.timestamp).max(0.0);
                self.out.alerts.push(ReplayAlert {
                    t,
                    id: alert.id,
                    text: alert.text,
                    color: alert.color,
                });
            }
        }

        // the board going away (boss dead, fight over) is recorded as an empty one, so playback clears it too
        if (over || timers.boss_board().is_none()) && self.out.board.last().is_some_and(|b| !b.rows.is_empty()) {
            let t = self.secs(now).max(0.0);
            self.out.board.push(ReplayBoard {
                t,
                ..Default::default()
            });
        }
        if !over && let Some(board) = timers.boss_board() {
            let t = self.secs(now).max(0.0);
            // model seconds → seconds since this fight's start
            let shift = self.secs(board.start) as f64;
            let secs = |x: f64| (x + shift) as f32;
            let turn = board
                .turn
                .as_ref()
                .map(|(a, from, to)| (a.clone(), secs(*from), secs(*to)));
            let rows: Vec<BoardRow> = board
                .rows
                .iter()
                .map(|r| BoardRow {
                    ability: r.ability.clone(),
                    prio: r.prio,
                    off_cooldown: r.off_cooldown.is_finite().then(|| secs(r.off_cooldown)),
                    free: r.free.is_finite().then(|| secs(r.free)),
                    last: r.last.map(secs),
                })
                .collect();
            let next = board.next.map(secs);
            let canceled_at = board.canceled_at.map(secs);
            if self
                .out
                .board
                .last()
                .is_none_or(|b| b.rows != rows || b.turn != turn || b.next != next || b.canceled_at != canceled_at)
            {
                self.out.board.push(ReplayBoard {
                    t,
                    turn,
                    rows,
                    next,
                    canceled_at,
                });
            }
        }

        let at = self.secs(now);
        let active = if over { Vec::new() } else { timers.active_timers() };
        let mut seen = Vec::with_capacity(active.len());
        for timer in active {
            let listed = [TimerDisplayTarget::TimersA, TimerDisplayTarget::TimersB]
                .into_iter()
                .any(|target| timer.displays_on(target));
            // a dropped ability's bar left the list (its X is drawn from the run's end)
            if !listed || timer.is_dropped() {
                continue;
            }
            let key = TimerKey::new(&timer.definition_id, timer.instance_id);
            match self.open.get_mut(&key) {
                Some(open) if open.started_at == timer.started_at => {
                    open.on_time_from = timer.window_start().min(timer.expires_at);
                    open.held = timer.is_held(now);
                    self.out.timers[open.index].upcoming |= timer.is_held(now);
                    let ties = &mut self.out.timers[open.index].ties;
                    if ties.last().map_or(0, |s| s.1) != timer.block {
                        ties.push((at, timer.block));
                    }
                    // a wait_for_ability timer's end moves with the boss model; recorded as the player
                    // sees it (a late move in the last seconds holds the bar as "~0")
                    let shown = timer.shown_end();
                    if open.expires_at != shown {
                        open.expires_at = shown;
                        let end = (shown - timer.started_at).num_milliseconds() as f32 / 1000.0;
                        let run = &mut self.out.timers[open.index];
                        if run.moves.is_empty() {
                            run.moves.push((run.start, run.end));
                        }
                        run.end = run.start + end;
                        run.stop = run.end;
                        run.moves.push((at, run.end));
                        // clamped to the bar's start: a bar moved out of a short start draws its full window
                        run.window_secs = timer.window_secs();
                    }
                }
                _ => {
                    if let Some(restarted) = self.open.remove(&key) {
                        self.close(restarted, timer.started_at.min(now), true);
                    }
                    let (start, end) = (self.secs(timer.started_at), self.secs(timer.expires_at));
                    self.open.insert(
                        key.clone(),
                        OpenTimer {
                            index: self.out.timers.len(),
                            started_at: timer.started_at,
                            expires_at: timer.expires_at,
                            on_time_from: timer.window_start().min(timer.expires_at),
                            held: false,
                        },
                    );
                    self.out.timers.push(ReplayTimer {
                        id: timer.definition_id.clone(),
                        name: timer.name.clone(),
                        start: start.max(0.0),
                        end,
                        stop: end,
                        ended: ReplayTimerEnd::default(),
                        show_at_secs: timer.show_at_secs,
                        color: timer.color,
                        icon_ability_id: timer.icon_ability_id,
                        moves: Vec::new(),
                        upcoming: false,
                        window_secs: timer.window_secs(),
                        model: timer.model,
                        ties: if timer.block > 0 {
                            vec![(at, timer.block)]
                        } else {
                            Vec::new()
                        },
                    });
                }
            }
            seen.push(key);
        }
        drop(timers);

        let gone: Vec<TimerKey> = self.open.keys().filter(|key| !seen.contains(key)).cloned().collect();
        for key in gone {
            if let Some(timer) = self.open.remove(&key) {
                let index = timer.index;
                self.close(timer, now, false);
                let out = &mut self.out.timers[index];
                if out.ended == ReplayTimerEnd::Canceled && removed.contains(&key.definition_id) {
                    out.ended = ReplayTimerEnd::Removed;
                }
            }
        }
        !over
    }

    /// Drops what the warm-up lines produced: none of it belongs to the recorded fight
    fn discard(&mut self, session: &ParsingSession) {
        self.state.take();
        if let Some(timers) = session.timer_manager() {
            let mut timers = timers.lock().unwrap_or_else(|p| p.into_inner());
            timers.take_model_removals();
            timers.take_fired_alerts();
        }
    }

    /// When the timers next need a look before `until`: the next one to run
    /// out, or a step of the clock
    fn next_step(&self, now: NaiveDateTime, until: NaiveDateTime) -> Option<NaiveDateTime> {
        let step = now + Duration::milliseconds(STEP_MS);
        let next = self
            .open
            .values()
            .filter(|timer| timer.expires_at > now)
            .map(|timer| timer.expires_at)
            .min()
            .map_or(step, |expiry| expiry.min(step));
        (next < until).then_some(next)
    }
}

/// Runs an encounter's lines through the timers of its area's bosses.
/// Every timer starts visible, whatever the local player's role.
pub fn replay_timers(
    lines: ReplayLines,
    bosses: Vec<LoadedBoss>,
    preferences: TimerPreferences,
    display: TimerDisplay,
    local_player_id: Option<i64>,
) -> std::io::Result<ReplayTimers> {
    let file = std::fs::File::open(lines.path)?;
    let mmap = unsafe { Mmap::map(&file)? };
    let bytes = mmap.as_ref();

    let mut manager = TimerManager::new()
        .without_game_time_interpolation()
        .without_role_filtering()
        .with_model_removals();
    manager.set_preferences(preferences);
    manager.set_display(display);
    // the replay records the board too
    manager.set_board_enabled(true);
    // A log resumed after a disconnect has no entry line to learn the player from
    if let Some(id) = local_player_id {
        manager.set_local_player_id(id);
    }
    let mut recorder = Recorder::default();
    let mut session = ParsingSession::timer_replay(manager);
    session.add_signal_handler(Box::new(recorder.state.clone()));
    // Bosses only: a replayed pull has no area rules to apply
    session.install_area_definitions(0, bosses.into(), false);

    let parser = LogParser::for_file(lines.path, lines.session_date);
    let mut clock: Option<NaiveDateTime> = None;
    let mut start = 0usize;
    let ends = memchr_iter(b'\n', bytes).chain((!bytes.ends_with(b"\n")).then_some(bytes.len()));
    for (number, end) in (1u64..).zip(ends) {
        let raw = &bytes[start..end];
        start = end + 1;
        if number > lines.end {
            break;
        }
        if number < lines.warm_from.unwrap_or(lines.start) && Some(number) != lines.area_entered {
            continue;
        }
        let warming = number < lines.start && lines.warm_from.is_some_and(|from| number >= from);
        let (line, _, _) = WINDOWS_1252.decode(raw);
        let Some(event) = parser.parse_line(number, line.trim_end_matches('\r')) else {
            continue;
        };
        let at = event.timestamp;
        if warming {
            // The live tick, with nothing recorded
            while let Some(now) = clock
                && now + Duration::milliseconds(STEP_MS) < at
            {
                let step = now + Duration::milliseconds(STEP_MS);
                session.tick_timers_at(step);
                clock = Some(step);
            }
            session.process_event(event);
            clock = Some(clock.map_or(at, |now| now.max(at)));
            recorder.discard(&session);
            continue;
        }
        if lines.warm_from.is_some() && recorder.not_before.is_none() {
            recorder.not_before = Some(at - Duration::milliseconds(START_SLACK_MS));
        }
        // Timers run out, repeat and chain between two lines
        while recorder.fight.is_some()
            && let Some(now) = clock
            && let Some(step) = recorder.next_step(now, at)
        {
            session.tick_timers_at(step);
            clock = Some(step);
            if !recorder.observe(&session, step) {
                return Ok(recorder.out);
            }
        }
        session.process_event(event);
        clock = Some(clock.map_or(at, |now| now.max(at)));
        let live = recorder.observe(&session, at);
        // Split differently than the fight on the map: its times would not line up
        if let (Some((began, _)), Some(expected)) = (recorder.fight, lines.fight_start)
            && (began - expected).num_milliseconds().abs() > START_SLACK_MS
        {
            tracing::warn!(%began, %expected, "Replayed timers start a different fight, dropped");
            return Ok(ReplayTimers::default());
        }
        if !live {
            break;
        }
    }
    // The log ended mid-fight: what is still running runs out
    if clock.is_some() {
        for timer in std::mem::take(&mut recorder.open).into_values() {
            recorder.out.timers[timer.index].stop = recorder.secs(timer.expires_at);
        }
    }
    Ok(recorder.out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: i64) -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 1, 1)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
            + Duration::seconds(secs)
    }

    #[test]
    fn cast_inside_window_is_expired_not_canceled() {
        // window opens at 28, forecast zero 30: the cast at 29 left the bar on time
        assert_eq!(end_reason(false, at(29), at(28)), ReplayTimerEnd::Expired);
        assert_eq!(end_reason(false, at(27), at(28)), ReplayTimerEnd::Canceled);
        assert_eq!(end_reason(true, at(27), at(28)), ReplayTimerEnd::Restarted);
    }
}
