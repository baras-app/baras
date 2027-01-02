use std::io::{self, BufWriter, StdoutLock, Write};
use std::time::{Duration, Instant};

use chrono::{SecondsFormat, Utc};
use serde::Serialize;

use crate::error::CliError;
use crate::output::LiveMessage;

/// Whoever reads can be gone, and only writing tells
const ALIVE_EVERY: Duration = Duration::from_secs(5);

/// Standard output, a message on each line
pub struct Stream {
    out: BufWriter<StdoutLock<'static>>,
    sent: Instant,
}

#[derive(Serialize)]
struct Line {
    #[serde(flatten)]
    message: LiveMessage,
    /// UTC, in milliseconds
    sent_at: String,
}

impl Stream {
    pub fn new() -> Self {
        Self {
            out: BufWriter::new(io::stdout().lock()),
            sent: Instant::now(),
        }
    }

    /// Call it often, also without messages
    pub fn send(&mut self, messages: &mut Vec<LiveMessage>) -> Result<(), CliError> {
        if messages.is_empty() {
            if self.sent.elapsed() < ALIVE_EVERY {
                return Ok(());
            }
            messages.push(LiveMessage::Alive);
        }
        self.write(messages).map_err(CliError::Messages)?;
        self.sent = Instant::now();
        Ok(())
    }

    fn write(&mut self, messages: &mut Vec<LiveMessage>) -> io::Result<()> {
        let sent_at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        for message in messages.drain(..) {
            let sent_at = sent_at.clone();
            serde_json::to_writer(&mut self.out, &Line { message, sent_at })?;
            self.out.write_all(b"\n")?;
        }
        self.out.flush()
    }
}
