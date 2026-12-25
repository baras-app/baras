use super::app_signals::AppSignals;
use super::combat_data::calculate_combat_data;
use super::effects_loop::effects_loop;
use super::log_loop::LogLoop;
use super::outgoing::Outbox;
use super::pull_files::write_pulls;
use super::{CombatService, LiveSession, MetricsTrigger, OverlayUpdate, SessionEvent, history};
use crate::mailbox;
use crate::state::{MutexExt, SharedState};
use baras_core::history::{area_resume_for, entry_at_start};
use baras_core::worker::ParseWorkerOutput;
use baras_engine::log::{Follower, LogError, LogPosition};
use baras_engine::{CombatEvent, Effects, Engine, Settings};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;
use tauri::Emitter;
use tokio::sync::{RwLock, mpsc};
use tracing::{error, info, warn};

impl CombatService {
    pub(super) async fn start_tailing(&mut self, path: PathBuf) {
        info!(path = %path.display(), "Opening log file");
        self.stop_tailing().await;
        // Its folder is about to be emptied, and the new log can have the same file names
        self.shared.query_context.clear().await;
        self.reset_for_new_file();
        let live = self.shared.is_live_tailing.load(Ordering::SeqCst);

        let (trigger_tx, trigger_rx) = mpsc::channel::<MetricsTrigger>(8);
        let (session_event_tx, session_event_rx) = mpsc::unbounded_channel::<SessionEvent>();

        let session_id = path
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("unknown")
            .to_string();
        let encounters_dir = baras_core::session_folders::encounters_dir(&session_id).unwrap_or_else(|e| {
            let dir = std::env::temp_dir().join("baras-encounters").join(&session_id);
            warn!(error = %e, dir = %dir.display(), "Failed to make this log's data folder, using a temporary one");
            dir
        });

        let session = self.new_session(path.clone(), encounters_dir.clone(), live).await;
        let session = Arc::new(RwLock::new(session));
        self.spawn_session_events(&session, session_event_rx);

        *self.shared.session.write().await = Some(session.clone());

        let _ = self
            .app_handle
            .emit("active-file-changed", path.to_string_lossy().to_string());

        let _ = self.app_handle.emit("new-session-started", ());

        // Subprocess avoids memory fragmentation
        let timer = Instant::now();
        let definitions_dir = crate::paths::bundled_encounters_dir(&self.app_handle);
        let parsed = history::run_worker(&path, &session_id, &encounters_dir, definitions_dir.as_deref()).await;
        // Waits for the lines after those the worker read: they can still change it
        let mut to_send = Vec::new();
        let from = match parsed {
            Ok(parsed) => self.import_worker_result(&session, parsed).await,
            // Any failure, a dev worker failing its build check included: read here from the first line
            Err(e) => {
                error!(error = %e, "Parse worker failed, falling back to in-process parse");
                None
            }
        };
        // The parsed part of the log emitted no DisciplineChanged. Before the lines after it are read: the durations of the
        // effects in them depend on the alacrity
        self.apply_alacrity_preset().await;
        self.shared.apply_engine_settings(None).await;

        let outbox = Outbox {
            shared: self.shared.clone(),
            trigger_tx: trigger_tx.clone(),
            session_event_tx,
            overlay_tx: self.overlay_tx.clone(),
            cmd_tx: self.cmd_tx.clone(),
            app_handle: self.app_handle.clone(),
        };
        let opened = Instant::now();
        let log = match open_log(path.clone(), from).await {
            Ok(follower) => {
                let last_context = self.shared.config.read().await.last_profile_context.clone();
                let signals = {
                    let session = session.read().await;
                    AppSignals::new(self.shared.clone(), &session, last_context, &mut to_send)
                };
                let mut log = LogLoop::new(session.clone(), follower, signals, outbox);
                let entry = match from {
                    Some(_) => None,
                    None => self.entry_at_start(&session, path.clone()).await,
                };
                log.catch_up(opened, live, entry, to_send).await;
                Some(log)
            }
            Err(e) => {
                error!(error = %e, path = %path.display(), "Failed to open the log");
                None
            }
        };
        info!(elapsed_ms = timer.elapsed().as_millis() as u64, "Parse completed");

        history::persist_pull_history(&session, &self.app_handle).await;
        let _ = self.app_handle.emit("session-updated", SessionEvent::FileLoaded);

        // The parse completing is the point where liveness can be judged (game closed,
        // no player, newest log blank), so the game-starting hold ends here
        self.shared.auto_hide.set_game_starting(false);
        self.overlay_tx.send(OverlayUpdate::AutoHideInputChanged);

        let _ = trigger_tx.try_send(MetricsTrigger::InitialLoad);

        if live && let Some(log) = log {
            let (writer_tx, writer_rx) = mpsc::unbounded_channel();
            self.writer_handle = Some(tokio::spawn(write_pulls(session, writer_rx)));
            self.tail_handle = Some(tokio::spawn(log.run(self.audio_tx.clone(), writer_tx)));
        }
        self.metrics_handle = Some(tokio::spawn(metrics_loop(
            self.shared.clone(),
            self.overlay_tx.clone(),
            trigger_rx,
        )));
        self.effects_handle = Some(tokio::spawn(effects_loop(
            self.shared.clone(),
            self.overlay_tx.clone(),
            self.icon_cache.clone(),
        )));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Session Setup
    // ─────────────────────────────────────────────────────────────────────────

    fn reset_for_new_file(&self) {
        if let Err(e) = baras_core::session_folders::clear_data_dir() {
            warn!(error = %e, "Failed to clear data directory");
        }

        self.overlay_tx.send(OverlayUpdate::ClearAllData);

        self.shared.raid_registry.locked().clear();
        // A conversation never spans log files
        self.shared.auto_hide.set_in_conversation(false);
        // Entity ids do not survive a session change (a user frame clear deliberately keeps the roster)
        self.shared.ability_roster.locked().clear();
        *self.shared.pvp_ocr_roster_started_at.locked() = None;
    }

    /// After the previous log's history is saved: a log that goes on after a crash looks up where it ended.
    async fn new_session(&self, path: PathBuf, encounters_dir: PathBuf, live: bool) -> LiveSession {
        let settings = Settings {
            timers: Self::load_timer_preferences().unwrap_or_default(),
            ..self.shared.engine_settings().await
        };
        let mut engine = Engine::new()
            .with_settings(settings)
            .with_encounters(self.encounters(live));
        // Old logs never show effect overlays
        if live {
            engine = engine.with_effects(Effects::from_definitions(self.definitions.clone()));
            if let Some(timer) = self.timer_to_go_on().await {
                engine = engine.with_run_timer(timer);
            }
        }
        let log = path.clone();
        let resume = tokio::task::spawn_blocking(move || area_resume_for(&log)).await;
        if let Ok(Some(resume)) = resume {
            engine = engine.with_area_resume(resume);
        }
        LiveSession::new(path, encounters_dir, engine, live)
    }

    /// For a log read here from its first line: what the parse worker puts before a log that goes on after a crash, so
    /// both date the area entry alike.
    async fn entry_at_start(&self, session: &RwLock<LiveSession>, log: PathBuf) -> Option<[CombatEvent; 2]> {
        let (previous, entry) = tokio::task::spawn_blocking(move || entry_at_start(&log)).await.ok()??;
        session.write().await.set_resumed_from(previous);
        Some(entry)
    }

    /// Holds only a `Weak`: events still queued when the session ends must not save its history again, over
    /// what `history::persist_final` wrote.
    fn spawn_session_events(
        &self,
        session: &Arc<RwLock<LiveSession>>,
        mut session_event_rx: mpsc::UnboundedReceiver<SessionEvent>,
    ) {
        let app_handle = self.app_handle.clone();
        let event_session = Arc::downgrade(session);
        tokio::spawn(async move {
            while let Some(event) = session_event_rx.recv().await {
                if matches!(event, SessionEvent::CombatEnded)
                    && let Some(session) = event_session.upgrade()
                {
                    history::persist_pull_history(&session, &app_handle).await;
                }
                let _ = app_handle.emit("session-updated", event);
            }
        });
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Worker Import
    // ─────────────────────────────────────────────────────────────────────────

    /// Returns where to read on, None for the first line
    async fn import_worker_result(
        &self,
        session: &Arc<RwLock<LiveSession>>,
        parsed: ParseWorkerOutput,
    ) -> Option<LogPosition> {
        info!(
            event_count = parsed.event_count,
            encounter_count = parsed.encounter_count,
            elapsed_ms = parsed.elapsed_ms as u64,
            area_id = parsed.area.area_id,
            area_name = %parsed.area.area_name,
            difficulty_id = parsed.area.difficulty_id,
            "Subprocess parse completed"
        );
        let checkpoint = parsed.checkpoint?;
        let position = checkpoint.position;
        let mut session = session.write().await;
        session.resume(checkpoint, parsed.encounters);
        let area_id = session.area().map_or(0, |area| area.id);
        if let Some(bosses) = session.area_bosses(area_id) {
            self.send_notes_from_bosses(bosses);
        }

        Some(position)
    }
}

/// On a blocking thread: opening in the middle looks for the log's first line
async fn open_log(path: PathBuf, from: Option<LogPosition>) -> Result<Follower, LogError> {
    let failed = path.clone();
    tokio::task::spawn_blocking(move || Follower::open(path, None, from))
        .await
        .unwrap_or_else(|e| Err(LogError::Open(failed, std::io::Error::other(e))))
}

async fn metrics_loop(
    shared: Arc<SharedState>,
    overlay_tx: mailbox::Sender<OverlayUpdate>,
    mut trigger_rx: mpsc::Receiver<MetricsTrigger>,
) {
    loop {
        // Timeout allows task cancellation
        let trigger = tokio::time::timeout(std::time::Duration::from_millis(100), trigger_rx.recv()).await;

        let trigger = match trigger {
            Ok(Some(t)) => t,
            Ok(None) => break,
            Err(_) => continue,
        };

        if let Some(data) = calculate_combat_data(&shared).await
            && !data.metrics.is_empty()
        {
            overlay_tx.send(OverlayUpdate::DataUpdated(data));
        }

        if matches!(trigger, MetricsTrigger::CombatStarted) {
            while shared.in_combat.load(Ordering::SeqCst) {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;

                if let Some(data) = calculate_combat_data(&shared).await
                    && !data.metrics.is_empty()
                {
                    overlay_tx.send(OverlayUpdate::DataUpdated(data));
                }
            }
        }
    }
}
