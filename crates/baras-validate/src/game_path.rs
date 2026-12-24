//! `Live`, as other programs use it. It reads what is there at open itself, or goes on from what the parse worker read.

use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::NaiveDateTime;

use baras_analysis::storage::{PullRecorder, StorageError};
use baras_core::worker::ParseWorkerOutput;
use baras_engine::{Effects, Encounters, Engine, Live, Step};

use crate::cue_log::CueLog;
use crate::isolated::Error;
use crate::live_path::LiveOutput;

/// Follows a growing log. `at` is the game time that has come; no line is seen early.
pub struct GamePath {
    live: Live,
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
            if let Some(pull) = self.recorder.record(engine, step)
                && let Err(e) = pull.write(&self.dir)
            {
                self.failed.get_or_insert(e);
            }
        }
    }
}

impl GamePath {
    /// The log as it is now, whatever it holds. `parsed`: by the parse worker
    pub fn open(
        log: PathBuf,
        parsed: Option<ParseWorkerOutput>,
        rows_dir: &Path,
        definitions: &Path,
        at: NaiveDateTime,
    ) -> Result<Self, Error> {
        let instant = Instant::now();
        let mut live = Live::file(log)
            .with_encounters(Encounters::folder(definitions.join("encounters"))?)
            .with_effects(Effects::folder(definitions.join("effects"))?);
        let mut pulls = 0;
        if let Some(parsed) = parsed
            && let Some(checkpoint) = parsed.checkpoint
        {
            pulls = checkpoint.pulls();
            live = live.resume_from(checkpoint, parsed.encounters);
        }
        let mut rows = Rows {
            recorder: PullRecorder::new(pulls, Some(4_096)),
            dir: rows_dir.to_path_buf(),
            failed: None,
        };
        let live = live.start_with(instant, |engine, step| rows.add(engine, &step))?;
        Ok(Self {
            live,
            opened_at: at,
            instant,
            rows,
            cues: CueLog::default(),
        })
    }

    /// Reads all complete lines, then ticks
    pub fn advance(&mut self, at: NaiveDateTime) -> Result<(), Error> {
        let passed = (at - self.opened_at).to_std().unwrap_or_default();
        self.live
            .update_with(self.instant + passed, |engine, step| self.rows.add(engine, &step))?;
        self.cues.add(at, self.live.take_cues(), self.live.take_new_targets());
        Ok(())
    }

    /// A fight still going stays open and gets no Parquet file, as in the worker
    pub fn output(self, event_count: usize) -> Result<LiveOutput, Error> {
        if let Some(e) = self.rows.failed {
            return Err(e.into());
        }
        Ok(LiveOutput {
            summary: ParseWorkerOutput::of(self.live.engine(), event_count),
            cues: self.cues.lines,
        })
    }
}
