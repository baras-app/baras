//! `Live`, as other programs use it. It reads what is there at open itself, without a parse worker.

use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::NaiveDateTime;

use baras_core::storage::{FinishedPull, PullRecorder, StorageError};
use baras_core::{Effects, Encounters, Engine, Game, Live, Step};

use crate::cue_log::CueLog;
use crate::isolated::Error;
use crate::live_path::LiveOutput;

/// Follows a growing log. `at` is the game time that has come; no line is seen early.
pub struct GamePath {
    game: Game,
    opened_at: NaiveDateTime,
    instant: Instant,
    rows: Rows,
    cues: CueLog,
}

/// Writes a Parquet file per pull
struct Rows {
    recorder: PullRecorder,
    dir: PathBuf,
    failed: Option<StorageError>,
}

impl Rows {
    fn add(&mut self, engine: &Engine, step: &Step) {
        for step in step.before.iter().chain([step]) {
            if let Some(pull) = self.recorder.record(engine, step) {
                self.write(&pull);
            }
        }
    }

    fn write(&mut self, pull: &FinishedPull) {
        if let Err(e) = pull.write(&self.dir) {
            self.failed.get_or_insert(e);
        }
    }
}

impl GamePath {
    /// The log as it is now, whatever it holds
    pub fn open(log: PathBuf, rows_dir: &Path, definitions: &Path, at: NaiveDateTime) -> Result<Self, Error> {
        let instant = Instant::now();
        let mut rows = Rows {
            recorder: PullRecorder::new(0, 4_096),
            dir: rows_dir.to_path_buf(),
            failed: None,
        };
        let game = Live::file(log, None)
            .with_encounters(Encounters::folder(definitions.join("encounters"))?)
            .with_effects(Effects::folder(definitions.join("effects"))?)
            .start_with(instant, |engine, step| rows.add(engine, &step))?;
        Ok(Self {
            game,
            opened_at: at,
            instant,
            rows,
            cues: CueLog::default(),
        })
    }

    /// Reads all complete lines, then ticks
    pub fn advance(&mut self, at: NaiveDateTime) -> Result<(), Error> {
        let passed = (at - self.opened_at).to_std().unwrap_or_default();
        self.game
            .update_with(self.instant + passed, |engine, step| self.rows.add(engine, &step))?;
        self.cues.add(at, self.game.take_cues(), self.game.take_new_targets());
        Ok(())
    }

    /// Also leaves every Parquet file in the output folder. A fight still going stays open, as in the worker. The
    /// caller fills in position and event count
    pub fn output(mut self) -> Result<LiveOutput, Error> {
        if let Some(pull) = self.rows.recorder.finish() {
            self.rows.write(&pull);
        }
        if let Some(e) = self.rows.failed {
            return Err(e.into());
        }
        Ok(LiveOutput {
            summary: self.game.cache().to_worker_output(0, 0, 0),
            cues: self.cues.lines,
        })
    }
}
