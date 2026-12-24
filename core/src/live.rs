//! Follows the log the game is writing, or plays an old one as if it were written now. Synchronous, no threads.
//!
//! ```no_run
//! use baras_core::{Encounters, Live};
//!
//! let encounters = Encounters::folder("definitions/encounters")?;
//! let mut game = Live::follow("CombatLogs").with_encounters(encounters).start()?;
//! loop {
//!     game.update()?;
//!     if let Some(now) = game.now() {
//!         for bar in game.boss_timers().iter().filter(|bar| bar.is_visible(now)) {
//!             println!("{} {:.1}", bar.name, bar.remaining(now));
//!         }
//!     }
//!     std::thread::sleep(std::time::Duration::from_millis(50));
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod follow;
mod replay;
mod runner;
mod ticks;

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::effects::NewTargetInfo;
use crate::encounter::summary::EncounterSummary;
use crate::engine::{Checkpoint, Cue, Effects, Encounters, Engine, Step};
use crate::log::{Log, LogDate, LogError};

use follow::Follow;
use replay::Replay;
use runner::Runner;
pub use ticks::LiveTicks;

/// What to follow and what to look for in it
pub struct Live {
    input: Input,
    encounters: Option<Encounters>,
    effects: Option<Effects>,
    resume: Option<Resume>,
}

/// What the parse worker read of a log
struct Resume {
    checkpoint: Checkpoint,
    fights: Vec<EncounterSummary>,
}

enum Input {
    Folder(PathBuf),
    File(PathBuf, Option<LogDate>),
    Replay(Log, f64),
}

impl Live {
    /// The newest log in the game's folder, and each newer one the game starts. The folder may still be empty.
    pub fn follow(folder: impl Into<PathBuf>) -> Self {
        Self::new(Input::Folder(folder.into()))
    }

    /// This log only. A renamed one needs its date
    pub fn file(path: impl Into<PathBuf>, date: Option<LogDate>) -> Self {
        Self::new(Input::File(path.into(), date))
    }

    /// A finished log, from its first line and with its own pauses. Seconds left are the game's: at speed 2 a bar with
    /// 10 seconds left ends in 5.
    pub fn replay(log: Log, speed: f64) -> Self {
        Self::new(Input::Replay(log, speed))
    }

    fn new(input: Input) -> Self {
        Self {
            input,
            encounters: None,
            effects: None,
            resume: None,
        }
    }

    /// Goes on where the parse worker stopped if the first log opened is the one it read, else from its first line.
    /// `fights` are all that ended before the checkpoint. A replay ignores it
    #[doc(hidden)]
    pub fn resume_from(self, checkpoint: Checkpoint, fights: Vec<EncounterSummary>) -> Self {
        Self {
            resume: Some(Resume { checkpoint, fights }),
            ..self
        }
    }

    pub fn with_encounters(self, encounters: Encounters) -> Self {
        Self {
            encounters: Some(encounters),
            ..self
        }
    }

    pub fn with_effects(self, effects: Effects) -> Self {
        Self {
            effects: Some(effects),
            ..self
        }
    }

    /// Reads what is already in the log, so a fight going on is picked up in the middle.
    pub fn start(self) -> Result<Game, LogError> {
        self.start_with(Instant::now(), |_, _| {})
    }

    /// `start` with the time given and each step of the lines already there, see `Game::update_with`
    pub fn start_with(self, at: Instant, mut on_step: impl FnMut(&Engine, Step)) -> Result<Game, LogError> {
        let mut runner = Runner::new(self.encounters, self.effects);
        let source = match self.input {
            Input::Replay(log, speed) => Source::Replay(Replay::new(log.events()?, speed)),
            Input::Folder(folder) => Source::Follow(Follow::newest_in(folder)),
            Input::File(path, date) => Source::Follow(Follow::file(path, date)),
        };
        let source = match source {
            Source::Follow(mut follow) => {
                follow.resume = self.resume;
                follow.start(&mut runner, at, &mut on_step)?;
                Source::Follow(follow)
            }
            replay => replay,
        };
        Ok(Game { runner, source })
    }
}

/// The game as its log tells it. Every view of the `Engine` works on it: `fight`, `boss_timers`, `effects`, `status`.
pub struct Game {
    runner: Runner,
    source: Source,
}

enum Source {
    Follow(Follow),
    Replay(Replay),
}

impl Deref for Game {
    type Target = Engine;

    fn deref(&self) -> &Engine {
        &self.runner.engine
    }
}

impl Game {
    /// Reads what is new and lets time pass. Call it every 30 to 100 ms. Returns the new lines and whatever else
    /// caused a signal. After an error the next call tries again.
    ///
    /// The last update of a log closes its fight. The one after it only starts a new `Engine` for the next log, so
    /// `log_number` has changed before the first step of that.
    pub fn update(&mut self) -> Result<Vec<Step>, LogError> {
        let mut steps = Vec::new();
        self.update_with(Instant::now(), |_, step| steps.push(step))?;
        Ok(steps)
    }

    /// `update` with the time given, and with the engine as it was right after each step. `PullRecorder` needs that:
    /// after `update` the engine is already past the last line.
    pub fn update_with(&mut self, at: Instant, mut on_step: impl FnMut(&Engine, Step)) -> Result<(), LogError> {
        match &mut self.source {
            Source::Follow(follow) => follow.update(&mut self.runner, at, &mut on_step),
            Source::Replay(replay) => replay.update(&mut self.runner, at, &mut on_step),
        }
    }

    /// Everything to say and show since the last call
    pub fn take_cues(&mut self) -> Vec<Cue> {
        self.runner.engine.take_cues()
    }

    /// Players the local player put an effect on since the last call, for raid frames
    pub fn take_new_targets(&mut self) -> Vec<NewTargetInfo> {
        self.runner.engine.take_new_targets()
    }

    /// The one followed now. None while the folder has none, and in a replay
    pub fn log(&self) -> Option<&Path> {
        match &self.source {
            Source::Follow(follow) => follow.path(),
            Source::Replay(_) => None,
        }
    }

    /// Changes with every log opened: fights and their ids then start again
    pub fn log_number(&self) -> u32 {
        self.runner.logs
    }

    /// The replay has played its last line. Following never ends
    pub fn is_over(&self) -> bool {
        matches!(&self.source, Source::Replay(replay) if replay.over)
    }
}
