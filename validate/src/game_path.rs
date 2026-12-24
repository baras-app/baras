//! `Live`, as other programs use it. It reads what is there at open itself, without a parse worker.
//! Parquet files are not written yet.

use std::path::PathBuf;
use std::time::Instant;

use chrono::NaiveDateTime;

use baras_core::{Effects, Encounters, Game, Live};

use crate::cue_log::CueLog;
use crate::isolated::Error;
use crate::live_path::{LiveOutput, LivePath};

pub struct GamePath {
    log: PathBuf,
    definitions: PathBuf,
    open: Option<Open>,
    cues: CueLog,
}

struct Open {
    game: Game,
    game_time: NaiveDateTime,
    instant: Instant,
}

impl GamePath {
    pub fn new(log: PathBuf, definitions: PathBuf) -> Self {
        Self {
            log,
            definitions,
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
            .start_with(instant, |_, _| {})?;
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
        open.game.update_with(open.instant + passed, |_, _| {})?;
        self.cues.add(at, open.game.take_cues(), open.game.take_new_targets());
        Ok(())
    }

    /// A fight still going stays open, as in the other path
    fn output(&mut self) -> Result<LiveOutput, Error> {
        let open = self.open.take().ok_or("the log is not open")?;
        Ok(LiveOutput {
            summary: open.game.cache().to_worker_output(0, 0, 0),
            cues: std::mem::take(&mut self.cues.lines),
        })
    }
}
