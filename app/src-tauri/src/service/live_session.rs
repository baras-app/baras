use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use baras_analysis::query::LiveSnapshot;
use baras_analysis::storage::{FightRecorder, FightRows};
use baras_core::log_folder::parse_log_filename;
use baras_engine::fight::summary::FinishedFight;
use baras_engine::live::LiveTicks;
use baras_engine::{Checkpoint, CombatEvent, Engine, GameTime, Step};

/// Small enough that the copy of the last chunk each live query takes stays cheap
const CHUNK_ROWS: usize = 4096;

pub(super) type OnStep<'a> = &'a mut dyn FnMut(&Engine, &Step);

/// The open log: its engine and the rows of its fights. What reads the file is the `LogLoop`, so that waiting for the
/// disk never holds this one's lock.
pub struct LiveSession {
    engine: Engine,
    ticks: LiveTicks,
    pulls: Pulls,
    path: PathBuf,
    encounters_dir: PathBuf,
    live: bool,
    /// The finished fight the overlays show instead of the newest
    picked: Option<u64>,
}

struct Pulls {
    recorder: FightRecorder,
    /// Over, but not on disk yet: queries read them from here
    unwritten: Vec<Arc<FightRows>>,
    /// Those of `unwritten` nobody took to write yet
    ended: Vec<Arc<FightRows>>,
}

impl Deref for LiveSession {
    type Target = Engine;

    fn deref(&self) -> &Engine {
        &self.engine
    }
}

impl DerefMut for LiveSession {
    fn deref_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }
}

impl LiveSession {
    pub(super) fn new(path: PathBuf, encounters_dir: PathBuf, engine: Engine, live: bool) -> Self {
        Self {
            engine,
            ticks: LiveTicks::default(),
            pulls: Pulls::from_file(0),
            path,
            encounters_dir,
            live,
            picked: None,
        }
    }

    /// Opened as the log being written
    pub(super) fn is_live(&self) -> bool {
        self.live
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// From the file name
    pub fn started(&self) -> Option<GameTime> {
        parse_log_filename(self.path.file_name()?.to_str()?).map(|(_, started)| started)
    }

    pub(super) fn encounters_dir(&self) -> &Path {
        &self.encounters_dir
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Running
    // ─────────────────────────────────────────────────────────────────────────

    pub(super) fn resume(&mut self, checkpoint: Checkpoint, fights: Vec<FinishedFight>) {
        self.pulls = Pulls::from_file(checkpoint.fights());
        self.engine.resume(checkpoint, fights);
    }

    /// Of a log being written
    pub(super) fn live_line(&mut self, event: CombatEvent, on_step: OnStep<'_>) {
        let pulls = &mut self.pulls;
        self.ticks.line(&mut self.engine, event, &mut |engine, step| {
            pulls.record(engine, &step);
            on_step(engine, &step);
        });
        self.unpick_in_combat();
    }

    pub(super) fn tick(&mut self, now: GameTime, on_step: OnStep<'_>) {
        let pulls = &mut self.pulls;
        self.ticks.tick(&mut self.engine, now, &mut |engine, step| {
            pulls.record(engine, &step);
            on_step(engine, &step);
        });
    }

    /// Of a finished log
    pub(super) fn old_line(&mut self, event: CombatEvent, on_step: OnStep<'_>) {
        let entry = self.engine.entry_lines(&event).into_iter().flatten();
        for line in entry.chain([event]) {
            let step = self.engine.push(line);
            self.pulls.record(&self.engine, &step);
            on_step(&self.engine, &step);
        }
        self.unpick_in_combat();
    }

    /// Closes a fight the finished log ends in
    pub(super) fn finish(&mut self, on_step: OnStep<'_>) {
        let step = self.engine.finish();
        self.pulls.record(&self.engine, &step);
        on_step(&self.engine, &step);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Fight on the overlays
    // ─────────────────────────────────────────────────────────────────────────

    /// Until the next fight starts, `None` for the newest. False when that changes nothing
    pub(super) fn pick_fight(&mut self, fight: Option<u64>) -> bool {
        let Some(fight_id) = fight else {
            return self.picked.take().is_some();
        };
        if self.in_combat() || self.engine.finished_fight(fight_id).is_none() {
            return false;
        }
        // The newest needs no pick: its live view knows more than its summary
        let newest = match self.engine.latest_fight() {
            Some(fight) => Some(fight.fight_id()),
            None => self.engine.fights().last().map(|fight| fight.fight_id),
        };
        self.picked = (newest != Some(fight_id)).then_some(fight_id);
        true
    }

    pub(super) fn picked_fight(&self) -> Option<&FinishedFight> {
        self.engine.finished_fight(self.picked?)
    }

    /// For good, so the overlays stay on the new fight once it is over
    fn unpick_in_combat(&mut self) {
        if self.picked.is_some() && self.in_combat() {
            self.picked = None;
        }
    }

    /// Not in the grace window after combat: a pick there counts, unless the fight goes on
    fn in_combat(&self) -> bool {
        self.engine.fight().is_some_and(|fight| fight.is_in_combat())
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Rows
    // ─────────────────────────────────────────────────────────────────────────

    pub(super) fn live_rows(&self) -> LiveSnapshot {
        self.pulls.recorder.live().into()
    }

    pub(super) fn unwritten_pull(&self, file: u32) -> Option<Arc<FightRows>> {
        self.pulls.unwritten.iter().find(|pull| pull.file == file).cloned()
    }

    /// Since the last call. Each stays an `unwritten_pull` until `pull_written`
    pub(super) fn take_ended_pulls(&mut self) -> Vec<Arc<FightRows>> {
        std::mem::take(&mut self.pulls.ended)
    }

    pub(super) fn pull_written(&mut self, file: u32) {
        self.pulls.unwritten.retain(|pull| pull.file != file);
    }
}

impl Pulls {
    fn from_file(next_file: u32) -> Self {
        Self {
            recorder: FightRecorder::new(next_file, Some(CHUNK_ROWS)),
            unwritten: Vec::new(),
            ended: Vec::new(),
        }
    }

    fn record(&mut self, engine: &Engine, step: &Step) {
        if let Some(pull) = self.recorder.record(engine, step) {
            let pull = Arc::new(pull);
            self.unwritten.push(pull.clone());
            self.ended.push(pull);
        }
    }
}
