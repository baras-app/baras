use super::combat_data::calculate_combat_data;
use super::effects_loop::effects_loop;
use super::log_loop::LogLoop;
use super::operation_timer::Now;
use super::outgoing::{Outbox, Outgoing};
use super::pull_files::write_pulls;
use super::{CombatService, LiveSession, MetricsTrigger, OverlayUpdate, ServiceCommand, SessionEvent, history};
use crate::mailbox;
use crate::state::{MutexExt, SharedState};
use baras_core::context::{instance_context, resolve};
use baras_core::engine::TimerScope;
use baras_core::game_data::Discipline;
use baras_core::history::AreaResume;
use baras_core::log::{Follower, LogError, Position};
use baras_core::state::ipc::ParseWorkerOutput;
use baras_core::timers::TimerPreferences;
use baras_core::{Effects, Encounters, Engine, SessionCache};
use baras_types::ProfileContext;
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
        let encounters_dir = baras_core::storage::encounters_dir(&session_id)
            .unwrap_or_else(|_| std::env::temp_dir().join("baras-encounters"));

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
        let mut to_send = Vec::new();
        let from = match parsed {
            Ok(parsed) => self.import_worker_result(&session, parsed, live, &mut to_send).await,
            // Any failure, a dev worker failing its build check included: read here from the first line
            Err(e) => {
                error!(error = %e, "Parse worker failed, falling back to in-process parse");
                None
            }
        };
        self.apply_session_settings(&session).await;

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
                let mut log = LogLoop::new(session.clone(), follower, outbox);
                log.catch_up(opened, live, to_send).await;
                // Going on in the same kind of area as before starts no clock of its own
                if live && from.is_none() {
                    self.backfill_operation_timer(session.read().await.cache());
                }
                Some(log)
            }
            Err(e) => {
                error!(error = %e, path = %path.display(), "Failed to open the log");
                None
            }
        };
        info!(elapsed_ms = timer.elapsed().as_millis() as u64, "Parse completed");

        history::persist_pull_history(&session, &self.app_handle).await;
        history::restore_parsely_links(&session, &self.shared).await;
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
        if let Err(e) = baras_core::storage::clear_data_dir() {
            warn!(error = %e, "Failed to clear data directory");
        }

        self.overlay_tx.send(OverlayUpdate::ClearAllData);

        self.shared.raid_registry.locked().clear();
        // A conversation never spans log files
        self.shared.auto_hide.set_in_conversation(false);
        // Entity ids do not survive a session change (a user frame clear deliberately keeps the roster)
        self.shared.ability_roster.locked().clear();
        *self.shared.pvp_ocr_roster_started_at.locked() = None;
        self.shared.current_area_id.store(0, Ordering::SeqCst);
    }

    /// After the previous log's history is saved: a log that goes on after a crash looks up where it ended.
    async fn new_session(&self, path: PathBuf, encounters_dir: PathBuf, live: bool) -> LiveSession {
        let preferences = baras_core::paths::timer_preferences_file()
            .and_then(|path| {
                TimerPreferences::load(&path)
                    .inspect_err(|e| warn!(error = %e, "Failed to load timer preferences"))
                    .ok()
            })
            .unwrap_or_default();
        let mut engine = {
            let config = self.shared.config.read().await;
            let encounters = Encounters::loader(self.definition_loader())
                .with_preferences(preferences)
                .with_display(config.timer_display.clone())
                .with_boss_board(self.shared.boss_board_enabled.load(Ordering::Relaxed))
                .scope(if live { TimerScope::All } else { TimerScope::ForPhases });
            let engine = Engine::new().with_encounters(encounters);
            // Old logs never show effect overlays
            if live {
                let effects = Effects::definitions(self.definitions.clone());
                engine.with_effects(effects.alacrity(config.alacrity_percent).latency_ms(config.latency_ms))
            } else {
                engine
            }
        };
        let log = path.clone();
        let resume = tokio::task::spawn_blocking(move || AreaResume::for_log(&log)).await;
        if let Ok(Some(resume)) = resume {
            engine = engine.with_area_resume(resume);
        }
        LiveSession::new(path, encounters_dir, engine)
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

    /// The parsed part of the log emitted no DisciplineChanged. Before the lines after it are read: the durations of
    /// the effects in them depend on the alacrity.
    async fn apply_session_settings(&self, session: &Arc<RwLock<LiveSession>>) {
        self.apply_alacrity_preset().await;
        let (alacrity, latency, display) = {
            let config = self.shared.config.read().await;
            (config.alacrity_percent, config.latency_ms, config.timer_display.clone())
        };
        let mut session = session.write().await;
        session.set_alacrity(alacrity);
        session.set_latency(latency);
        session.set_timer_display(display);
        session.set_boss_board(self.shared.boss_board_enabled.load(Ordering::Relaxed));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Worker Import
    // ─────────────────────────────────────────────────────────────────────────

    /// Returns where to read on, None for the first line. `to_send` waits for the lines after that: they can still change
    /// it.
    async fn import_worker_result(
        &self,
        session: &Arc<RwLock<LiveSession>>,
        parsed: ParseWorkerOutput,
        live: bool,
        to_send: &mut Vec<Outgoing>,
    ) -> Option<Position> {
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
        let cache = session.cache();
        let area = &cache.current_area;

        // So timer definition reloads work
        if area.area_id != 0 {
            self.shared.current_area_id.store(area.area_id, Ordering::SeqCst);
        }
        if cache.player_initialized {
            self.sync_player_context(cache, to_send);
        }
        if let Some(bosses) = session.area_bosses(area.area_id) {
            self.send_notes_from_bosses(bosses);
        }

        if live {
            self.backfill_operation_timer(cache);
        }
        Some(position)
    }

    /// Resuming live mid-instance (app restart, reconnect): the clock picks up the run so far. Historical opens never
    /// drive it.
    fn backfill_operation_timer(&self, cache: &SessionCache) {
        let area = &cache.current_area;
        if let Some(at) = cache.recorded_run_start()
            && self
                .shared
                .operation_timer
                .locked()
                .backfill(at, (area.area_id, area.difficulty_id), Now::current())
        {
            info!(run_started = %at, "Backfilled the operation timer");
            self.emit_operation_timer_tick();
        }
    }

    /// `AppSignals` never sees the signals the subprocess consumed
    fn sync_player_context(&self, cache: &SessionCache, to_send: &mut Vec<Outgoing>) {
        let player_id = cache.player.id;
        self.shared.last_player_id.store(player_id, Ordering::SeqCst);
        let discipline = cache.player_disciplines.get(&player_id).map(|p| p.discipline_id);
        let Some(discipline) = discipline.and_then(Discipline::from_guid) else {
            return;
        };
        let role = discipline.role();
        self.shared.last_player_role.store(role.to_u8(), Ordering::SeqCst);
        // Auto-switching signals were consumed by the subprocess, so a change while the app was closed
        // would keep the wrong profile until the next area transition. Gated on is_live_tailing; a file
        // without an area yet (disconnect log) waits for its AreaEntered.
        let area = &cache.current_area;
        if area.area_id != 0 {
            let (instance, group_size) = instance_context(area.area_id, area.difficulty_id);
            let context = ProfileContext {
                character: resolve(cache.player.name).to_string(),
                instance,
                group_size,
                role,
            };
            // `AppSignals` starts from it, so the next pull doesn't re-decide
            *self.shared.profile_context.locked() = Some(context.clone());
            to_send.push(Outgoing::Command(ServiceCommand::AutoSwitchProfile { context }));
        }
    }
}

/// On a blocking thread: opening in the middle looks for the log's first line
async fn open_log(path: PathBuf, from: Option<Position>) -> Result<Follower, LogError> {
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
