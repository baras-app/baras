//! `Live`, as other programs use it. It reads what is there at open itself, without a parse worker.

use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::NaiveDateTime;

use baras_core::storage::{FinishedPull, PullRecorder, StorageError};
use baras_core::{Effects, Encounters, Engine, Game, Live, Step};

use crate::cue_log::CueLog;
use crate::isolated::Error;
use crate::live_path::{LiveOutput, LivePath};

pub struct GamePath {
    log: PathBuf,
    definitions: PathBuf,
    rows: Rows,
    open: Option<Open>,
    cues: CueLog,
}

struct Open {
    game: Game,
    game_time: NaiveDateTime,
    instant: Instant,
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
    pub fn new(log: PathBuf, rows_dir: &Path, definitions: PathBuf) -> Self {
        Self {
            log,
            definitions,
            rows: Rows {
                recorder: PullRecorder::new(0, 4_096),
                dir: rows_dir.to_path_buf(),
                failed: None,
            },
            open: None,
            cues: CueLog::default(),
        }
    }
}

impl LivePath for GamePath {
    fn open(&mut self, at: NaiveDateTime) -> Result<(), Error> {
        let instant = Instant::now();
        let game = Live::file(&self.log, None)
            .with_encounters(Encounters::folder(self.definitions.join("encounters"))?)
            .with_effects(Effects::folder(self.definitions.join("effects"))?)
            .start_with(instant, |engine, step| self.rows.add(engine, &step))?;
        self.open = Some(Open {
            game,
            game_time: at,
            instant,
        });
        Ok(())
    }

    fn line(&mut self, at: NaiveDateTime) -> Result<(), Error> {
        self.tick(at)
    }

    /// An update reads and ticks in one go
    fn tick(&mut self, at: NaiveDateTime) -> Result<(), Error> {
        let open = self.open.as_mut().ok_or("the log is not open")?;
        let passed = (at - open.game_time).to_std().unwrap_or_default();
        open.game
            .update_with(open.instant + passed, |engine, step| self.rows.add(engine, &step))?;
        self.cues.add(at, open.game.take_cues(), open.game.take_new_targets());
        Ok(())
    }

    /// A fight still going stays open, as in the other path
    fn output(&mut self) -> Result<LiveOutput, Error> {
        let open = self.open.take().ok_or("the log is not open")?;
        if let Some(pull) = self.rows.recorder.finish() {
            self.rows.write(&pull);
        }
        if let Some(e) = self.rows.failed.take() {
            return Err(e.into());
        }
        Ok(LiveOutput {
            summary: open.game.cache().to_worker_output(0, 0, 0),
            cues: std::mem::take(&mut self.cues.lines),
        })
    }
}
