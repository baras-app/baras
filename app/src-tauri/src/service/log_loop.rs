use super::app_signals::AppSignals;
use super::cues::{play, show_texts};
use super::outgoing::{Outbox, Outgoing, keep_lasting};
use super::pull_files::write_pull;
use super::raid_frames::register_targets;
use super::{LiveSession, MetricsTrigger, ServiceCommand, SessionEvent};
use crate::audio::AudioSender;
use baras_analysis::storage::FightRows;
use baras_engine::log::{Follower, LogLine, Progress};
use baras_engine::{CombatEvent, Engine, Step, shown};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, info, warn};

/// Bars and cues are never later than this
const ROUND: Duration = Duration::from_millis(30);
const PIECE: usize = 64 * 1024;
/// In one round, so overlays get to read in between
const MAX_PIECES: usize = 4;
const MAX_READ_PAUSE: Duration = Duration::from_secs(5);
/// About 4 s in all
const CATCH_UP_RETRIES: u32 = 6;
const SLOW_LOCK: Duration = Duration::from_millis(50);

/// Feeds the open log to its session. Reads without the session's lock, then takes it once for all that was read.
pub(super) struct LogLoop {
    session: Arc<RwLock<LiveSession>>,
    follower: Follower,
    signals: AppSignals,
    outbox: Outbox,
    failed_reads: u32,
    read_again: Option<Instant>,
}

impl LogLoop {
    pub fn new(session: Arc<RwLock<LiveSession>>, follower: Follower, signals: AppSignals, outbox: Outbox) -> Self {
        Self {
            signals,
            session,
            follower,
            outbox,
            failed_reads: 0,
            read_again: None,
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Lines already there
    // ─────────────────────────────────────────────────────────────────────────

    /// They play no cue, and of their messages and those in `out` only what still holds goes out. A log that is not
    /// `live` ends here.
    /// `entry`: the lines a disconnect kept out of the log, read before its first one.
    pub async fn catch_up(
        &mut self,
        opened: Instant,
        live: bool,
        entry: Option<[CombatEvent; 2]>,
        mut out: Vec<Outgoing>,
    ) {
        if let Some(entry) = entry {
            let entry = entry.into_iter().map(|event| LogLine { event, byte: 0 }).collect();
            self.old_lines(entry, live, &mut out).await;
        }
        let mut lines = Vec::new();
        let mut count = 0;
        let mut failed = 0;
        loop {
            let left = self.follower.behind().min(PIECE as u64) as usize;
            if left == 0 {
                break;
            }
            match self.follower.read(&mut lines, left) {
                Ok(Progress::Lines(n)) => {
                    count += n;
                    failed = 0;
                }
                Ok(Progress::Idle | Progress::Replaced) => break,
                // Lines left unread here are read as new ones, with their cues
                Err(e) if failed < CATCH_UP_RETRIES => {
                    failed += 1;
                    debug!(error = %e, failed, "Failed to read the lines already in the log, trying again");
                    tokio::time::sleep(ROUND * 2u32.pow(failed)).await;
                    continue;
                }
                Err(e) => {
                    warn!(error = %e, left = self.follower.behind(), "Failed to read the lines already in the log");
                    break;
                }
            }
            self.old_lines(std::mem::take(&mut lines), live, &mut out).await;
        }
        if live {
            let mut session = self.session.write().await;
            if let Some(last_line) = session.now() {
                let in_fight = session.fight().is_some();
                let opened_at = self.follower.caught_up(last_line, in_fight, opened);
                session.caught_up(opened_at);
            }
        } else {
            let last = self.follower.unfinished_line().into_iter().collect();
            self.old_lines(last, live, &mut out).await;
            let signals = &mut self.signals;
            let ended = {
                let mut session = self.session.write().await;
                session.finish(&mut |engine, step| signals.on_step(step, engine, &mut out));
                session.take_ended_pulls()
            };
            keep_lasting(&mut out);
            self.write(ended).await;
        }
        info!(lines = count, live, "Read the lines already in the log");

        self.outbox.send(out);
        if live && self.outbox.shared.in_combat.load(Ordering::SeqCst) {
            info!("Opened in the middle of a fight");
            self.outbox.send(vec![
                Outgoing::Metrics(MetricsTrigger::CombatStarted),
                Outgoing::Session(SessionEvent::CombatStarted),
            ]);
        }
    }

    async fn old_lines(&mut self, lines: Vec<LogLine>, live: bool, out: &mut Vec<Outgoing>) {
        let signals = &mut self.signals;
        let (targets, last_line, ended) = {
            let mut session = self.session.write().await;
            for line in lines {
                let mut on_step = |engine: &Engine, step: &Step| signals.on_step(step, engine, out);
                match live {
                    true => session.live_line(line.event, &mut on_step),
                    false => session.old_line(line.event, &mut on_step),
                }
            }
            session.take_cues();
            (
                session.take_new_targets(),
                session.last_line_at(),
                session.take_ended_pulls(),
            )
        };
        keep_lasting(out);
        register_targets(&self.outbox.shared, targets, last_line);
        self.write(ended).await;
    }

    /// Waits, so a whole log never piles up in memory
    async fn write(&self, ended: Vec<Arc<FightRows>>) {
        for pull in ended {
            write_pull(&self.session, pull).await;
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Lines being written
    // ─────────────────────────────────────────────────────────────────────────

    /// Until the task is aborted or the file is replaced
    pub async fn run(mut self, audio_tx: AudioSender, writer_tx: mpsc::UnboundedSender<Arc<FightRows>>) {
        loop {
            match self.go_on(Instant::now(), &audio_tx, &writer_tx).await {
                Progress::Lines(_) => tokio::task::yield_now().await,
                Progress::Idle => tokio::time::sleep(ROUND).await,
                Progress::Replaced => {
                    let path = self.follower.path().to_path_buf();
                    info!(path = %shown(&path), "The log was replaced or shortened, opening it again");
                    self.outbox
                        .send(vec![Outgoing::Command(ServiceCommand::LogReplaced(path))]);
                    return;
                }
            }
        }
    }

    async fn go_on(
        &mut self,
        at: Instant,
        audio_tx: &AudioSender,
        writer_tx: &mpsc::UnboundedSender<Arc<FightRows>>,
    ) -> Progress {
        let (lines, read) = self.read(at);
        // The lines still to come are older than now
        let all_read = !matches!(read, Progress::Lines(_));
        self.round(lines, all_read, at, audio_tx, writer_tx).await;
        read
    }

    /// `Progress::Lines` when there may be more. After an error the next one waits, while the bars go on.
    fn read(&mut self, at: Instant) -> (Vec<LogLine>, Progress) {
        let mut all = Vec::new();
        if self.read_again.is_some_and(|again| at < again) {
            return (all, Progress::Idle);
        }
        let mut lines = Vec::new();
        for _ in 0..MAX_PIECES {
            let read = match self.follower.read(&mut lines, PIECE) {
                Ok(read) => read,
                Err(e) => {
                    if self.failed_reads == 0 {
                        warn!(error = %e, "Failed to read the log, trying again");
                    }
                    self.failed_reads += 1;
                    let pause = ROUND * 2u32.pow(self.failed_reads.min(8));
                    self.read_again = Some(at + pause.min(MAX_READ_PAUSE));
                    return (all, Progress::Idle);
                }
            };
            if self.failed_reads > 0 {
                info!(failed = self.failed_reads, "Reading the log works again");
                self.failed_reads = 0;
                self.read_again = None;
            }
            all.append(&mut lines);
            if !matches!(read, Progress::Lines(_)) {
                return (all, read);
            }
        }
        let count = all.len();
        (all, Progress::Lines(count))
    }

    async fn round(
        &mut self,
        lines: Vec<LogLine>,
        all_read: bool,
        at: Instant,
        audio_tx: &AudioSender,
        writer_tx: &mpsc::UnboundedSender<Arc<FightRows>>,
    ) {
        let signals = &mut self.signals;
        let mut out = Vec::new();
        let waiting = Instant::now();
        let (cues, targets, last_line, ended) = {
            let mut session = self.session.write().await;
            let waited = waiting.elapsed();
            if waited > SLOW_LOCK {
                debug!(waited_ms = waited.as_millis() as u64, "Waited for the session");
            }
            let mut on_step = |engine: &Engine, step: &Step| signals.on_step(step, engine, &mut out);
            for line in lines {
                self.follower.on_line(&line.event, at);
                session.live_line(line.event, &mut on_step);
            }
            if all_read && let Some(now) = self.follower.now(at) {
                session.tick(now, &mut on_step);
            }
            let cues = session.take_cues();
            // Before the lock is free: the effects loop could send this round's bars first
            show_texts(&cues, &self.outbox.overlay_tx);
            (
                cues,
                session.take_new_targets(),
                session.last_line_at(),
                session.take_ended_pulls(),
            )
        };
        self.outbox.send(out);
        play(cues, audio_tx);
        register_targets(&self.outbox.shared, targets, last_line);
        for pull in ended {
            let _ = writer_tx.send(pull);
        }
    }
}

#[cfg(test)]
#[path = "log_loop_tests.rs"]
mod tests;
