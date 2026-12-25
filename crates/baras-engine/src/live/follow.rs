use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::Resume;
use super::runner::{OnStep, Runner};
use crate::log::{Follower, LogDate, LogError, LogLine, Progress, game_log_started, map, newest_log};
use crate::shown;

const PIECE: usize = 64 * 1024;
/// In one update, so the caller gets to draw in between
const MAX_PIECES: usize = 4;
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// Follows one log, or the newest one of a folder
pub(super) struct Follow {
    folder: Option<Folder>,
    date: Option<LogDate>,
    log: Option<OpenLog>,
    /// Opened by the next update: the steps of this one still belong to the engine of the old log
    next: Option<Next>,
    /// For the first log opened
    pub resume: Option<Resume>,
    lines: Vec<LogLine>,
}

struct Next {
    path: PathBuf,
    /// Nothing was logged between the log open now and this one
    directly_after: bool,
}

struct Folder {
    path: PathBuf,
    looked: Option<Instant>,
}

struct OpenLog {
    follower: Follower,
    opened: Instant,
    catching_up: bool,
}

impl Follow {
    pub fn newest_in(folder: PathBuf) -> Self {
        Self {
            folder: Some(Folder {
                path: folder,
                looked: None,
            }),
            date: None,
            log: None,
            next: None,
            resume: None,
            lines: Vec::new(),
        }
    }

    pub fn file(path: PathBuf, date: Option<LogDate>) -> Self {
        Self {
            folder: None,
            date,
            log: None,
            next: Some(Next {
                path,
                directly_after: false,
            }),
            resume: None,
            lines: Vec::new(),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.log.as_ref().map(|log| log.follower.path())
    }

    pub fn unread_lines(&self) -> u64 {
        self.log.as_ref().map_or(0, |log| log.follower.unread_lines())
    }

    pub fn is_catching_up(&self) -> bool {
        self.log.as_ref().is_some_and(|log| log.catching_up)
    }

    /// Through the lines already there. Without a log the updates go on looking for one, also after an error: only a
    /// file the caller named has to be there.
    pub fn start(&mut self, runner: &mut Runner, at: Instant, on_step: OnStep<'_>) -> Result<(), LogError> {
        match self.read_what_is_there(runner, at, on_step) {
            Err(e) if self.folder.is_some() => {
                tracing::debug!(error = %e, "Could not read the newest log yet");
                Ok(())
            }
            result => result,
        }
    }

    fn read_what_is_there(&mut self, runner: &mut Runner, at: Instant, on_step: OnStep<'_>) -> Result<(), LogError> {
        self.look_for_newer(at)?;
        while self.next.is_some() || self.is_catching_up() {
            self.update(runner, at, on_step)?;
        }
        Ok(())
    }

    pub fn update(&mut self, runner: &mut Runner, at: Instant, on_step: OnStep<'_>) -> Result<(), LogError> {
        // One that cannot be opened yet is found again by the next look
        if let Some(next) = self.next.take() {
            return self.open(next, runner, at);
        }
        let Some(log) = &mut self.log else {
            return self.look_for_newer(at);
        };
        if log.catching_up {
            return log.catch_up(runner, &mut self.lines, on_step);
        }
        match log.read(runner, &mut self.lines, at, on_step)? {
            Progress::Lines(_) => return Ok(()),
            Progress::Replaced => {
                self.next = Some(Next {
                    path: log.follower.path().to_path_buf(),
                    directly_after: false,
                });
            }
            Progress::Idle => {
                // The log at hand can go on without the folder
                if let Err(e) = self.look_for_newer(at) {
                    tracing::debug!(error = %e, "Could not look for a newer log");
                }
            }
        }
        if self.next.is_some() {
            runner.finish(on_step);
        }
        Ok(())
    }

    fn open(&mut self, next: Next, runner: &mut Runner, at: Instant) -> Result<(), LogError> {
        let resumes = match &self.resume {
            Some(resume) => resume.is_of(&next.path, self.date)?,
            None => false,
        };
        let from = self.resume.as_ref().filter(|_| resumes);
        let from = from.map(|resume| resume.checkpoint.position);
        let follower = Follower::open(next.path, self.date, from)?;
        tracing::info!(path = %shown(follower.path()), resumed = resumes, "Following a log");
        // Only now: after an error it is needed for the next try
        let resume = self.resume.take().filter(|_| resumes);
        runner.restart(self.path().filter(|_| next.directly_after));
        self.log = Some(OpenLog {
            follower,
            opened: at,
            catching_up: true,
        });
        if let Some(Resume { checkpoint, fights }) = resume {
            runner.engine.resume(checkpoint, fights);
        }
        Ok(())
    }

    fn look_for_newer(&mut self, at: Instant) -> Result<(), LogError> {
        let Some(folder) = &mut self.folder else {
            return Ok(());
        };
        if folder
            .looked
            .is_some_and(|looked| at.saturating_duration_since(looked) < LOOK_EVERY)
        {
            return Ok(());
        }
        folder.looked = Some(at);
        let current = self.log.as_ref().and_then(|log| game_log_started(log.follower.path()));
        let newest = match newest_log(&folder.path, current) {
            // The game makes the folder with its first log
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            newest => newest.map_err(|e| LogError::Open(folder.path.clone(), e))?,
        };
        self.next = newest.map(|newest| Next {
            path: newest.path,
            directly_after: !newest.skips_one,
        });
        Ok(())
    }
}

impl Resume {
    fn is_of(&self, path: &Path, date: Option<LogDate>) -> Result<bool, LogError> {
        let name = path.file_name().map(|name| name.to_string_lossy());
        let started = LogDate::find(date, name.as_deref())?.started_at(&map(path)?);
        Ok(started.is_some() && started == self.checkpoint.log_started)
    }
}

impl OpenLog {
    /// One piece of the lines that were there at open. They say nothing: it is over.
    fn catch_up(&mut self, runner: &mut Runner, lines: &mut Vec<LogLine>, on_step: OnStep<'_>) -> Result<(), LogError> {
        let left = self.follower.behind().min(PIECE as u64) as usize;
        if left > 0 {
            let read = self.follower.read(lines, left).map_err(LogError::Read)?;
            for line in lines.drain(..) {
                runner.line(line.event, on_step);
            }
            runner.engine.take_cues();
            if matches!(read, Progress::Lines(_)) {
                return Ok(());
            }
        }
        self.catching_up = false;
        if let Some(last_line) = runner.engine.now() {
            let in_fight = runner.engine.fight().is_some();
            let opened_at = self.follower.caught_up(last_line, in_fight, self.opened);
            runner.engine.caught_up(opened_at);
        }
        Ok(())
    }

    fn read(
        &mut self,
        runner: &mut Runner,
        lines: &mut Vec<LogLine>,
        at: Instant,
        on_step: OnStep<'_>,
    ) -> Result<Progress, LogError> {
        for _ in 0..MAX_PIECES {
            let read = self.follower.read(lines, PIECE).map_err(LogError::Read)?;
            for line in lines.drain(..) {
                self.follower.on_line(&line.event, at);
                runner.line(line.event, on_step);
            }
            // Not before every line is read: the ones still to come are older than now
            if !matches!(read, Progress::Lines(_)) {
                if let Some(now) = self.follower.now(at) {
                    runner.tick(now, on_step);
                }
                return Ok(read);
            }
        }
        Ok(Progress::Lines(0))
    }
}
