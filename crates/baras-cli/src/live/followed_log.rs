use std::path::PathBuf;
use std::time::{Duration, Instant};

use baras_engine::log::{LogDate, LogError, log_started_at};
use baras_engine::{GameTime, Live, RULES_VERSION, SCHEMA_VERSION, VERSION};

use crate::output::{LiveMessage, ProblemCode};

const LOOK_EVERY: Duration = Duration::from_secs(1);

/// What to say about the log itself: which one it is, and trouble with it
pub struct FollowedLog {
    pub replayed: Option<PathBuf>,
    pub date: Option<LogDate>,
    pub names_hidden: bool,
    pub definitions_hash: Option<String>,
    pub trouble: Trouble,
    /// The `log` message sent last
    pub introduced: Option<LiveMessage>,
}

/// Sent already
#[derive(Default)]
pub struct Trouble {
    unreadable: Option<String>,
    is_gone: bool,
    looked: Option<Instant>,
    unparsed_lines: u64,
}

impl FollowedLog {
    /// For the log followed now, whose trouble starts anew
    pub fn introduce(&mut self, live: &Live, out: &mut Vec<LiveMessage>) {
        self.trouble = Trouble::default();
        let path = self.replayed.as_deref().or(live.log());
        let started = path.and_then(|path| log_started_at(path, self.date).ok());
        let message = LiveMessage::Log {
            schema_version: SCHEMA_VERSION,
            rules_version: RULES_VERSION,
            engine_version: VERSION.to_string(),
            definitions_hash: self.definitions_hash.clone(),
            path: path
                .filter(|_| !self.names_hidden)
                .map(|path| path.to_string_lossy().into_owned()),
            started: started.map(|at| GameTime::from_log(at).iso()),
        };
        self.introduced = Some(message.clone());
        out.push(message);
    }
}

impl Trouble {
    /// Once, however often it is tried again
    pub fn unreadable(&mut self, error: &LogError, out: &mut Vec<LiveMessage>) {
        let text = error.to_string();
        if self.unreadable.as_ref() != Some(&text) {
            out.push(problem(ProblemCode::LogUnreadable, text.clone(), None));
            self.unreadable = Some(text);
        }
    }

    /// The log had something new
    pub fn readable(&mut self) {
        self.unreadable = None;
    }

    pub fn look(&mut self, live: &Live, at: Instant, out: &mut Vec<LiveMessage>) {
        let lines = live.unparsed_lines();
        // At the first one, then each time there are ten times as many
        if lines > 0 && lines >= self.unparsed_lines * 10 {
            self.unparsed_lines = lines;
            let text = format!("lines of the log that could not be read: {lines}");
            out.push(problem(ProblemCode::UnparsedLines, text, Some(lines)));
        }

        if self
            .looked
            .is_some_and(|looked| at.saturating_duration_since(looked) < LOOK_EVERY)
        {
            return;
        }
        self.looked = Some(at);
        let is_gone = live.log().is_some_and(|log| matches!(log.try_exists(), Ok(false)));
        if is_gone && !self.is_gone {
            let text = "the log was moved, renamed or deleted".to_string();
            out.push(problem(ProblemCode::LogGone, text, None));
        }
        self.is_gone = is_gone;
    }
}

fn problem(code: ProblemCode, text: String, count: Option<u64>) -> LiveMessage {
    LiveMessage::Problem { code, text, count }
}
