//! Today's live path: `ParsingSession` behind `Reader::tail_log_file`, opened as `service/tailing.rs` in the app does.
//! Functions carry the name of the one they repeat, with the calls in the same order.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use chrono::NaiveDateTime;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::RwLock;
use tokio::task::JoinHandle;

use baras_core::combat_log::{Reader, ReaderError};
use baras_core::context::{ParsingSession, extract_last_event_time, resolve};
use baras_core::effects::DefinitionSet;
use baras_core::encounter::EncounterState;
use baras_core::game_data::Difficulty;
use baras_core::state::{ParseWorkerOutput, SessionCache};
use baras_core::storage::encounter_filename;
use baras_core::timers::{Cue, CueKind};
use baras_types::TimerDisplay;

use crate::isolated::{Error, definition_loader, run_worker};
use crate::live_path::{LiveOutput, LivePath};
use crate::sim_clock;

/// `TAIL_SLEEP_DURATION` of the reader
const READER_SLEEP: Duration = Duration::from_millis(30);

/// tokio's clock is paused: it only moves when the reader sleeps and no file read is under way. Waiting on it
/// therefore returns after the reader has read to the end of the file and ticked, exactly once per sleep.
/// It is separate from `sim_clock`, which is what the session sees.
pub struct SessionPath {
    log: PathBuf,
    encounters_dir: PathBuf,
    worker: PathBuf,
    definitions: PathBuf,
    runtime: Runtime,
    tail: Option<Tail>,
    cues: CueLog,
}

struct Tail {
    session: Arc<RwLock<ParsingSession>>,
    task: JoinHandle<Result<(), ReaderError>>,
}

impl SessionPath {
    pub fn new(log: PathBuf, encounters_dir: PathBuf, worker: PathBuf, definitions: PathBuf) -> Result<Self, Error> {
        Ok(Self {
            log,
            encounters_dir,
            worker,
            definitions,
            runtime: Builder::new_current_thread().enable_time().start_paused(true).build()?,
            tail: None,
            cues: CueLog::default(),
        })
    }

    fn wait(&self, duration: Duration) {
        self.runtime.block_on(async { tokio::time::sleep(duration).await });
    }

    fn after_reader(&mut self, at: NaiveDateTime) -> Result<(), Error> {
        let tail = self.tail.as_ref().ok_or("the log is not open")?;
        if tail.task.is_finished() {
            return Err("the reader stopped".into());
        }
        let session = tail.session.try_read()?;
        self.cues.take(at, &session);
        Ok(())
    }

    fn new_session(&self) -> Result<ParsingSession, Error> {
        let mut effects = DefinitionSet::new();
        effects.add_from_dir(&self.definitions.join("effects"));
        let mut session = ParsingSession::new(self.log.clone(), effects);
        if let Some(path) = baras_core::paths::timer_preferences_file()
            && let Some(timers) = session.timer_manager()
        {
            timers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .load_preferences(&path)?;
        }
        session.set_timer_display(TimerDisplay::default());
        session.set_boss_board(false);
        session.set_definition_loader(Arc::new(definition_loader(&self.definitions)?));
        Ok(session)
    }
}

impl LivePath for SessionPath {
    /// `start_tailing`
    fn open(&mut self, at: NaiveDateTime) -> Result<(), Error> {
        sim_clock::set(at);
        let mut session = self.new_session()?;
        let parsed = run_worker(&self.worker, &self.log, &self.encounters_dir, &self.definitions, &[])?;
        import_worker_result(&mut session, &parsed, &self.encounters_dir);
        apply_session_settings(&session);
        self.cues.stale_cutoff = stale_alert_cutoff(&mut session, &self.log);

        let session = Arc::new(RwLock::new(session));
        let reader = Reader::from(self.log.clone(), session.clone());
        let task = self.runtime.spawn(reader.tail_log_file());
        self.tail = Some(Tail { session, task });
        // From here on the reader always wakes 1 ms before `wait(READER_SLEEP)` returns
        self.wait(Duration::from_millis(1));
        self.after_reader(at)
    }

    fn line(&mut self, at: NaiveDateTime) -> Result<(), Error> {
        self.tick(at)
    }

    /// The reader reads and ticks in one go, so a line and a tick are the same call
    fn tick(&mut self, at: NaiveDateTime) -> Result<(), Error> {
        sim_clock::set(at);
        self.wait(READER_SLEEP);
        self.after_reader(at)
    }

    fn output(&mut self) -> Result<LiveOutput, Error> {
        let tail = self.tail.take().ok_or("the log is not open")?;
        tail.task.abort();
        let mut session = tail.session.try_write()?;
        let summary = session
            .session_cache
            .as_ref()
            .ok_or("the session has no cache")?
            .to_worker_output(0, 0, 0);
        write_open_rows(&mut session);
        Ok(LiveOutput {
            summary,
            cues: std::mem::take(&mut self.cues.lines),
        })
    }
}

/// The worker also writes the rows after the last pull, a session only when a pull ends. The summary is already taken,
/// so ending one that never began changes nothing that is compared.
fn write_open_rows(session: &mut ParsingSession) {
    if session.encounter_writer().is_none_or(|writer| writer.is_empty()) {
        return;
    }
    if let Some(cache) = &mut session.session_cache {
        let lifecycle = &mut cache.current_encounter_mut().lifecycle;
        if lifecycle.state == EncounterState::NotStarted {
            lifecycle.state = EncounterState::InCombat;
        }
    }
    session.finalize_open_encounter();
}

// ─────────────────────────────────────────────────────────────────────────────
// Handoff, as in service/tailing.rs
// ─────────────────────────────────────────────────────────────────────────────

fn import_worker_result(session: &mut ParsingSession, parse_result: &ParseWorkerOutput, encounters_dir: &Path) {
    session.current_byte = Some(parse_result.end_pos);
    session.current_line = Some(parse_result.next_line);

    let mut player_context = None;
    if let Some(cache) = &mut session.session_cache {
        cache.restore_from_worker_output(parse_result);
        if cache.player_initialized {
            let discipline_id = cache
                .player_disciplines
                .get(&cache.player.id)
                .map(|p| p.discipline_id)
                .unwrap_or(0);
            player_context = Some((cache.player.id, discipline_id));
        }
        resume_encounter(cache, parse_result, encounters_dir);
    }

    if let Some((player_id, discipline_id)) = player_context {
        sync_player_context(session, player_id, discipline_id);
    }

    session.enable_live_parquet(encounters_dir.to_path_buf(), parse_result.encounter_count as u32);
    session.restore_area_definitions();
}

fn sync_player_context(session: &ParsingSession, player_id: i64, discipline_id: i64) {
    if let Some(tracker) = session.effect_tracker() {
        tracker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .set_player_context(player_id, discipline_id);
    }
    if let Some(timers) = session.timer_manager() {
        timers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .set_player_context(player_id, discipline_id);
    }
}

fn resume_encounter(cache: &mut SessionCache, parse_result: &ParseWorkerOutput, encounters_dir: &Path) {
    let incomplete_encounter_exists = encounters_dir
        .join(encounter_filename(parse_result.encounter_count as u32))
        .exists();
    if !incomplete_encounter_exists {
        cache.set_next_encounter_id(parse_result.encounter_count as u64);
        cache.push_new_encounter();
        return;
    }

    cache.set_next_encounter_id(parse_result.encounter_count as u64 + 1);
    let difficulty = Difficulty::from_difficulty_id(cache.current_area.difficulty_id);
    let area_id = Some(cache.current_area.area_id).filter(|id| *id != 0);
    let area_name = Some(cache.current_area.area_name.clone()).filter(|name| !name.is_empty());
    let area_entered_line = cache.current_area.entered_at_line;

    let enc = cache.current_encounter_mut();
    enc.id = parse_result.encounter_count as u64;
    enc.ident.set_difficulty(difficulty);
    enc.ident.set_area(area_id, area_name, area_entered_line);
}

/// With the settings of a fresh install
fn apply_session_settings(session: &ParsingSession) {
    session.set_effect_alacrity(0.0);
    session.set_effect_latency(0);
    session.set_timer_display(TimerDisplay::default());
    session.set_boss_board(false);
}

/// The app takes the file's age from its modified time; here the last line was written just now
fn stale_alert_cutoff(session: &mut ParsingSession, path: &Path) -> NaiveDateTime {
    let cutoff = session
        .last_event_time
        .or_else(|| {
            extract_last_event_time(path, session.game_session_date.unwrap_or_default())
                .ok()
                .flatten()
        })
        .unwrap_or(NaiveDateTime::MIN);
    if cutoff != NaiveDateTime::MIN {
        session.set_effects_opened_at(cutoff, chrono::Duration::zero());
    }
    cutoff
}

// ─────────────────────────────────────────────────────────────────────────────
// Cues, as in service/cues.rs
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Default)]
struct CueLog {
    stale_cutoff: NaiveDateTime,
    /// Countdown alerts come again on every tick; written once
    counting: HashSet<String>,
    lines: Vec<String>,
}

impl CueLog {
    fn take(&mut self, at: NaiveDateTime, session: &ParsingSession) {
        let mut cues: Vec<Cue> = Vec::new();
        let mut heard: Vec<String> = Vec::new();
        if let Some(timers) = session.timer_manager() {
            cues = timers.lock().unwrap_or_else(PoisonError::into_inner).take_cues();
        }
        if let Some(effects) = session.effect_tracker() {
            let mut effects = effects.lock().unwrap_or_else(PoisonError::into_inner);
            cues.extend(effects.take_cues());
            for target in effects.take_new_targets() {
                heard.push(format!("target {} {}", target.entity_id, resolve(target.name)));
            }
        }

        let mut counting = HashSet::new();
        for cue in cues.into_iter().filter(|cue| cue.time.naive() > self.stale_cutoff) {
            let what = match &cue.kind {
                CueKind::Countdown { seconds, .. } => format!("count {seconds}"),
                CueKind::Sound { file } => format!("sound {file:?} {:?}", cue.speech),
                CueKind::Text(alert) => {
                    if alert.remaining_secs.is_some() {
                        counting.insert(cue.id.clone());
                        if self.counting.contains(&cue.id) {
                            continue;
                        }
                    }
                    format!("text {:?}", alert.text)
                }
            };
            let time = cue.time.naive().format("%H:%M:%S%.3f");
            heard.push(format!("{:?} {} due {time} {what}", cue.source, cue.id));
        }
        self.counting = counting;

        // Within one tick the order is that of a hash map
        heard.sort();
        let at = at.format("%H:%M:%S%.3f");
        self.lines.extend(heard.into_iter().map(|line| format!("{at} {line}")));
    }
}
