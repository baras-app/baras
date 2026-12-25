//! Follows the log the game is writing, or plays an old one as if it were written now. Synchronous, no threads.
//!
//! ```no_run
//! use baras_engine::{Encounters, Live};
//!
//! let encounters = Encounters::from_folder("definitions/encounters")?;
//! let mut live = Live::follow("CombatLogs").with_encounters(encounters).start()?;
//! loop {
//!     live.update()?;
//!     let engine = live.engine();
//!     if let Some(now) = engine.now() {
//!         for bar in engine.boss_timers().iter().filter(|bar| bar.is_visible(now)) {
//!             println!("{} {:.1}", bar.name, bar.remaining(now));
//!         }
//!     }
//!     std::thread::sleep(std::time::Duration::from_millis(30));
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod follow;
mod replay;
mod runner;
#[cfg(test)]
mod tests;
mod ticks;

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::cue::Cue;
use crate::engine::{Checkpoint, Effects, Encounters, Engine, Settings, Step};
use crate::fight::summary::FinishedFight;
use crate::log::{Log, LogDate, LogError};
use crate::signal::EntityRef;

use follow::Follow;
use replay::Replay;
use runner::Runner;
pub use ticks::LiveTicks;

/// What to follow and what to look for in it
pub struct LiveBuilder {
    input: Input,
    date: Option<LogDate>,
    encounters: Option<Encounters>,
    effects: Option<Effects>,
    settings: Settings,
    resume: Option<Resume>,
}

/// What the parse worker read of a log
struct Resume {
    checkpoint: Checkpoint,
    fights: Vec<FinishedFight>,
}

enum Input {
    Folder(PathBuf),
    File(PathBuf),
    Replay(Log, f64),
}

impl LiveBuilder {
    fn new(input: Input) -> Self {
        Self {
            input,
            date: None,
            encounters: None,
            effects: None,
            settings: Settings::default(),
            resume: None,
        }
    }

    /// For `Live::file`, when the log was renamed
    pub fn on_date(self, date: LogDate) -> Self {
        Self {
            date: Some(date),
            ..self
        }
    }

    /// Goes on where the parse worker stopped if the first log opened is the one it read, else from its first line.
    /// `fights` are all that ended before the checkpoint. A replay ignores it
    pub fn resume_from(self, checkpoint: Checkpoint, fights: Vec<FinishedFight>) -> Self {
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

    pub fn with_settings(self, settings: Settings) -> Self {
        Self { settings, ..self }
    }

    /// Reads what is already in the log, so a fight going on is picked up in the middle. Without a log yet, or one that
    /// cannot be opened yet, the updates go on trying. Fails for a `Live::file` that cannot be read, and for a replay.
    pub fn start(self) -> Result<Live, LogError> {
        self.start_with(Instant::now(), |_, _| {})
    }

    /// `start` with the time given and each step of the lines already there, see `Live::update_with`
    pub fn start_with(self, at: Instant, mut on_step: impl FnMut(&Engine, Step)) -> Result<Live, LogError> {
        let mut runner = Runner::new(self.encounters, self.effects, self.settings);
        runner.engine.say_versions();
        let source = match self.input {
            Input::Replay(log, speed) if speed.is_finite() && speed > 0.0 => {
                Source::Replay(Replay::new(log.events()?, speed))
            }
            Input::Replay(_, speed) => return Err(LogError::BadSpeed(speed)),
            Input::Folder(folder) => Source::Follow(Follow::newest_in(folder)),
            Input::File(path) => Source::Follow(Follow::file(path, self.date)),
        };
        let source = match source {
            Source::Follow(mut follow) => {
                follow.resume = self.resume;
                follow.start(&mut runner, at, &mut on_step)?;
                Source::Follow(follow)
            }
            replay => replay,
        };
        Ok(Live { runner, source })
    }
}

/// The game as its log tells it: `engine` has every view of it
pub struct Live {
    runner: Runner,
    source: Source,
}

enum Source {
    Follow(Follow),
    Replay(Replay),
}

impl Live {
    /// The newest log in the game's folder, and each newer one the game starts. The folder may still be empty or missing.
    /// A log that starts after a disconnect does not say where the player is: it goes on where the one before ended.
    pub fn follow(folder: impl Into<PathBuf>) -> LiveBuilder {
        LiveBuilder::new(Input::Folder(folder.into()))
    }

    /// This log only
    pub fn file(path: impl Into<PathBuf>) -> LiveBuilder {
        LiveBuilder::new(Input::File(path.into()))
    }

    /// A finished log, from its first line and with its own pauses. Seconds left are the game's: at speed 2 a bar with
    /// 10 seconds left ends in 5. The speed has to be above 0.
    pub fn replay(log: Log, speed: f64) -> LiveBuilder {
        LiveBuilder::new(Input::Replay(log, speed))
    }

    /// Of the log followed now
    pub fn engine(&self) -> &Engine {
        &self.runner.engine
    }

    /// Also for the logs to come, as the next two. See `Engine::set_settings`
    pub fn set_settings(&mut self, settings: Settings) {
        self.runner.engine.set_settings(settings);
    }

    /// See `Engine::set_encounters`
    pub fn set_encounters(&mut self, encounters: Encounters) {
        self.runner.set_encounters(encounters);
    }

    /// See `Engine::set_effects`
    pub fn set_effects(&mut self, effects: Effects) {
        self.runner.set_effects(effects);
    }

    /// Reads what is new and lets time pass. Call it every 30 to 100 ms. Returns the new lines and whatever else
    /// caused a signal. After an error the next call tries again.
    ///
    /// The last update of a log closes its fight. The one after it only starts a new `Engine` for the next log, so
    /// `log_number` has changed before the first step of that.
    pub fn update(&mut self) -> Result<Vec<Step>, LogError> {
        let mut steps = Vec::new();
        match self.update_with(Instant::now(), |_, step| steps.push(step)) {
            // Trouble that lasts comes again with the next call
            Err(e) if steps.is_empty() => Err(e),
            _ => Ok(steps),
        }
    }

    /// `update` with the time given, and with the engine as it was right after each step. `FightRecorder` needs that:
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
    pub fn take_new_targets(&mut self) -> Vec<EntityRef> {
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

    /// Lines so far of the log followed now that could not be read. More than a handful means the game changed its format
    pub fn unparsed_lines(&self) -> u64 {
        match &self.source {
            Source::Follow(follow) => follow.unread_lines(),
            Source::Replay(replay) => replay.unread_lines(),
        }
    }

    /// The updates now go through lines that were in the log before it was opened, as fast as they are called. What they
    /// return is over already, and they leave no cues.
    pub fn is_catching_up(&self) -> bool {
        matches!(&self.source, Source::Follow(follow) if follow.is_catching_up())
    }

    /// The replay has played its last line. Following never ends
    pub fn is_over(&self) -> bool {
        matches!(&self.source, Source::Replay(replay) if replay.over)
    }
}
