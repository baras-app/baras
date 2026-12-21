//! Log file tailing and the session's overlay data loops

use super::combat_data::calculate_combat_data;
use super::effects_loop::effects_loop;
use super::operation_timer::Now;
use super::signal_handler::CombatSignalHandler;
use super::{CombatService, MetricsTrigger, OverlayUpdate, ServiceCommand, SessionEvent, history};
use crate::state::SharedState;
use baras_core::Reader;
use baras_core::context::{IStr, ParsingSession, instance_context, resolve};
use baras_core::encounter::EncounterState;
use baras_core::game_data::{Difficulty, Discipline};
use baras_core::state::SessionCache;
use baras_core::state::ipc::ParseWorkerOutput;
use baras_types::ProfileContext;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tauri::Emitter;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, error, info, warn};

// ─────────────────────────────────────────────────────────────────────────────
// Parse Worker IPC
// ─────────────────────────────────────────────────────────────────────────────

use crate::state::MutexExt;

/// Fallback to streaming parse if subprocess fails.
/// Returns true if the session is in combat after parsing.
/// In historical mode (`is_live` false) an encounter left open at EOF is
/// finalized instead, and this always returns false.
async fn fallback_streaming_parse(
    reader: &Reader,
    session: &Arc<RwLock<ParsingSession>>,
    encounters_dir: PathBuf,
    is_live: bool,
) -> bool {
    let timer = std::time::Instant::now();
    let mut session_guard = session.write().await;
    let session_date = session_guard.game_session_date.unwrap_or_default();
    let result = reader.read_log_file_streaming(session_date, |event| {
        session_guard.process_event(event);
    });

    if let Ok((end_pos, event_count)) = result {
        session_guard.current_byte = Some(end_pos);

        // Enable live parquet writing so Data Explorer can query encounters
        // Start from encounter 0 since fallback doesn't write parquet files
        session_guard.enable_live_parquet(encounters_dir, 0);

        session_guard.finalize_session();
        session_guard.sync_timer_context();

        if !is_live {
            // Historical open: close an encounter left open at EOF so it
            // doesn't tick as live combat (see start_tailing handoff note)
            session_guard.finalize_open_encounter();
        }

        // Check if we're mid-combat
        let in_combat = if let Some(cache) = &session_guard.session_cache {
            cache.current_encounter().lifecycle.state == EncounterState::InCombat
        } else {
            false
        };

        info!(
            event_count,
            elapsed_ms = timer.elapsed().as_millis() as u64,
            in_combat,
            "Fallback streaming parse completed"
        );

        in_combat
    } else {
        false
    }
}

impl CombatService {
    pub(super) async fn start_tailing(&mut self, path: PathBuf) {
        info!(path = %path.display(), "Starting to tail log file");
        self.stop_tailing().await;
        self.reset_for_new_file();

        // Create trigger channel for signal-driven metrics updates (tokio channel - no spawn_blocking needed)
        let (trigger_tx, trigger_rx) = mpsc::channel::<MetricsTrigger>(8);
        // Create channel for frontend session events (replaces polling).
        // Unbounded tokio channel: `send` is sync (usable from the signal handler)
        // and `recv().await` never parks a runtime worker thread.
        let (session_event_tx, session_event_rx) = mpsc::unbounded_channel::<SessionEvent>();

        let session = self
            .new_session(path.clone(), trigger_tx.clone(), session_event_tx.clone())
            .await;
        let session = Arc::new(RwLock::new(session));
        self.spawn_session_events(&session, session_event_rx);

        // Update shared state
        *self.shared.session.write().await = Some(session.clone());

        // Notify frontend of active file change
        let _ = self
            .app_handle
            .emit("active-file-changed", path.to_string_lossy().to_string());

        // Notify frontend that a new session has started (reset UI state)
        let _ = self.app_handle.emit("new-session-started", ());

        // Create reader for live tailing (after subprocess parse)
        let reader = Reader::from(path.clone(), session.clone());

        // Parse historical file in subprocess to avoid memory fragmentation
        let timer = std::time::Instant::now();
        let session_id = path
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("unknown")
            .to_string();

        // Get encounters output directory
        let encounters_dir = baras_core::storage::encounters_dir(&session_id)
            .unwrap_or_else(|_| std::env::temp_dir().join("baras-encounters"));

        // Get boss definitions directory for phase detection
        let definitions_dir = crate::paths::bundled_encounters_dir(&self.app_handle);

        // Any failure, a dev worker failing its build check included, falls back to the
        // in-process parse
        let parsed = history::run_worker(&path, &session_id, &encounters_dir, definitions_dir.as_deref()).await;

        let in_combat = match parsed {
            Ok(parse_result) => {
                self.import_worker_result(&session, &reader, &parse_result, &encounters_dir)
                    .await
            }
            Err(e) => {
                error!(error = %e, "Parse worker failed, falling back to in-process parse");
                let in_combat = fallback_streaming_parse(
                    &reader,
                    &session,
                    encounters_dir.clone(),
                    self.shared.is_live_tailing.load(Ordering::SeqCst),
                )
                .await;
                if in_combat {
                    info!("Detected mid-combat startup (fallback parse)");
                }
                in_combat
            }
        };

        // Starting mid-encounter: set in_combat BEFORE emitting the event, so the
        // frontend gets the correct state when it fetches session info
        if in_combat {
            self.shared.in_combat.store(true, Ordering::SeqCst);
            let _ = trigger_tx.try_send(MetricsTrigger::CombatStarted);
            let _ = session_event_tx.send(SessionEvent::CombatStarted);
        }

        info!(elapsed_ms = timer.elapsed().as_millis() as u64, "Parse completed");

        // Re-parsed fights get their recorded Parsely links back, then the
        // frontend refreshes session info (in_combat is already set above)
        history::restore_parsely_links(&session, &self.shared).await;
        let _ = self.app_handle.emit("session-updated", "FileLoaded");

        // The parse completing is the point where liveness can be judged (game closed,
        // no player, newest log blank), so the game-starting hold ends here
        self.shared.auto_hide.set_game_starting(false);
        let _ = self.overlay_tx.try_send(OverlayUpdate::AutoHideInputChanged);

        // Trigger initial metrics send after file processing
        let _ = trigger_tx.try_send(MetricsTrigger::InitialLoad);

        self.apply_session_settings(&session).await;
        let stale_alert_cutoff = stale_alert_cutoff(&session, &path).await;

        self.tail_handle = Some(tokio::spawn(tail_loop(reader, path)));
        self.metrics_handle = Some(tokio::spawn(metrics_loop(
            self.shared.clone(),
            self.overlay_tx.clone(),
            trigger_rx,
        )));
        self.effects_handle = Some(tokio::spawn(effects_loop(
            self.shared.clone(),
            self.overlay_tx.clone(),
            self.audio_tx.clone(),
            self.icon_cache.clone(),
            stale_alert_cutoff,
        )));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Session Setup
    // ─────────────────────────────────────────────────────────────────────────

    /// Drop what belongs to the previous file
    fn reset_for_new_file(&self) {
        // Clear old parquet data from previous session
        if let Err(e) = baras_core::storage::clear_data_dir() {
            warn!(error = %e, "Failed to clear data directory");
        }

        // Clear all overlay data when switching files
        let _ = self.overlay_tx.try_send(OverlayUpdate::ClearAllData);

        // Clear raid registry when switching files (new session = fresh state)
        self.shared.raid_registry.locked().clear();
        // A conversation never spans log files
        self.shared.auto_hide.set_in_conversation(false);
        // Entity ids do not survive a session change, so neither can the
        // ability-cast roster (a user frame clear deliberately keeps it).
        self.shared.ability_roster.locked().clear();
        *self.shared.pvp_ocr_roster_started_at.locked() = None;
    }

    /// A parsing session for the file, with its settings and the signal handler
    async fn new_session(
        &self,
        path: PathBuf,
        trigger_tx: mpsc::Sender<MetricsTrigger>,
        session_event_tx: mpsc::UnboundedSender<SessionEvent>,
    ) -> ParsingSession {
        let mut session = ParsingSession::new(path, self.definitions.clone());

        // Historical opens never render effect overlays — skip effect
        // evaluation entirely (a resume-live re-runs start_tailing fresh)
        if !self.shared.is_live_tailing.load(Ordering::SeqCst) {
            session.disable_effect_tracking();
        }

        // Load timer preferences into the session's timer manager (Live mode only)
        if let Some(prefs_path) = baras_core::paths::timer_preferences_file()
            && let Some(timer_mgr) = session.timer_manager()
            && let Ok(mut mgr) = timer_mgr.lock()
            && let Err(e) = mgr.load_preferences(&prefs_path)
        {
            warn!(error = %e, "Failed to load timer preferences");
        }

        // Before the initial parse: a fight in progress at open gets the chosen bars (re-applied after
        // the parse for a change made meanwhile)
        session.set_timer_display(self.shared.config.read().await.timer_display.clone());
        session.set_boss_board(self.shared.boss_board_enabled.load(Ordering::Relaxed));

        // Area definitions install synchronously on AreaEntered
        session.set_definition_loader(self.definition_loader());

        // Reset area tracking for new session
        self.shared.current_area_id.store(0, Ordering::SeqCst);

        // Add signal handler that triggers metrics on combat state changes
        let handler = CombatSignalHandler::new(
            self.shared.clone(),
            trigger_tx,
            session_event_tx,
            self.overlay_tx.clone(),
            self.cmd_tx.clone(),
            self.app_handle.clone(),
        );
        session.add_signal_handler(Box::new(handler));
        session
    }

    /// Emit session events to the frontend (event-driven, not polled) and persist
    /// pull history once each fight's summary has landed.
    ///
    /// Holds only a `Weak` to the session: the session owns the signal handler
    /// that owns the sender, so a strong ref here would keep both alive forever
    /// and this task would never see the channel close after stop_tailing.
    fn spawn_session_events(
        &self,
        session: &Arc<RwLock<ParsingSession>>,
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
                // Emit event to frontend - they can fetch fresh data
                let _ = app_handle.emit("session-updated", format!("{:?}", event));
            }
        });
    }

    /// Set alacrity/latency from config for duration calculations: the parsed part
    /// of the log emitted no DisciplineChanged
    async fn apply_session_settings(&self, session: &Arc<RwLock<ParsingSession>>) {
        self.apply_alacrity_preset().await;
        let session_guard = session.read().await;
        let config = self.shared.config.read().await;
        session_guard.set_effect_alacrity(config.alacrity_percent);
        session_guard.set_effect_latency(config.latency_ms);
        session_guard.set_timer_display(config.timer_display.clone());
        session_guard.set_boss_board(self.shared.boss_board_enabled.load(Ordering::Relaxed));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Worker Import
    // ─────────────────────────────────────────────────────────────────────────

    /// Restore the session from the parse worker's output. Returns whether the
    /// session is mid-combat (live mode only).
    async fn import_worker_result(
        &self,
        session: &Arc<RwLock<ParsingSession>>,
        reader: &Reader,
        parse_result: &ParseWorkerOutput,
        encounters_dir: &Path,
    ) -> bool {
        let mut session_guard = session.write().await;

        // CRITICAL: Restore byte/line positions for live-tailing to work
        session_guard.current_byte = Some(parse_result.end_pos);
        session_guard.current_line = Some(parse_result.line_count);

        // Import session state from subprocess using shared IPC contract
        let mut player_context = None;
        if let Some(cache) = &mut session_guard.session_cache {
            // Restore player, area, disciplines, and encounter history
            let generation_count = cache.restore_from_worker_output(parse_result);

            debug!(
                area_id = parse_result.area.area_id,
                area_name = %parse_result.area.area_name,
                difficulty_id = parse_result.area.difficulty_id,
                generation = generation_count,
                "Imported state from subprocess"
            );

            // Sync current_area_id from subprocess so timer definition reloads work
            if parse_result.area.area_id != 0 {
                self.shared
                    .current_area_id
                    .store(parse_result.area.area_id, Ordering::SeqCst);
            }

            // Capture player context before releasing cache borrow.
            // discipline_id comes from player_disciplines (not cache.player,
            // which doesn't have it after worker restore)
            if cache.player_initialized {
                let disc_id = cache
                    .player_disciplines
                    .get(&cache.player.id)
                    .map(|p| p.discipline_id)
                    .unwrap_or(0);
                let area = (cache.current_area.area_id, cache.current_area.difficulty_id);
                player_context = Some((cache.player.id, disc_id, cache.player.name, area));
            }

            resume_encounter(cache, parse_result, encounters_dir);
        }

        if let Some((player_id, discipline_id, name, (area_id, difficulty_id))) = player_context {
            self.sync_player_context(&session_guard, player_id, discipline_id, name, area_id, difficulty_id);
        }

        // Enable live parquet writing (continues from where subprocess left off)
        session_guard.enable_live_parquet(encounters_dir.to_path_buf(), parse_result.encounter_count as u32);

        // Install the current area's definitions (before releasing lock)
        session_guard.restore_area_definitions();
        if let Some(bosses) = session_guard.area_bosses(parse_result.area.area_id) {
            self.send_notes_from_bosses(bosses);
        }

        session_guard.finalize_session();
        session_guard.sync_timer_context();

        let is_live = self.shared.is_live_tailing.load(Ordering::SeqCst);
        if !is_live {
            consume_handoff_tail(&mut session_guard, reader, parse_result);
        }

        // Record this log's pulls for the Historical tab
        if let Some(history) = history::build_pull_history(&session_guard) {
            history::save_in_background(history, self.app_handle.clone());
        }

        // Check if we're starting mid-encounter (live mode only)
        // This enables overlays to display data immediately when app starts during combat
        let mid_combat_startup = is_live
            && session_guard.session_cache.as_ref().is_some_and(|cache| {
                let enc = cache.current_encounter();
                let in_combat = enc.lifecycle.state == EncounterState::InCombat;
                if in_combat {
                    info!(
                        encounter_id = enc.id,
                        "Detected mid-combat startup - will enable overlays"
                    );
                }
                in_combat
            });

        let run_start = session_guard
            .session_cache
            .as_ref()
            .and_then(|c| c.recorded_run_start());
        drop(session_guard);

        info!(
            event_count = parse_result.event_count,
            encounter_count = parse_result.encounter_count,
            elapsed_ms = parse_result.elapsed_ms,
            "Subprocess parse completed"
        );

        // Resuming live mid-instance (app restart, reconnect): the clock picks up
        // the run so far. Historical opens never drive it.
        if self.shared.is_live_tailing.load(Ordering::SeqCst)
            && let Some(at) = run_start
            && self.shared.operation_timer.locked().backfill(at, Now::current())
        {
            info!(run_started = %at, "Backfilled the operation timer");
            self.emit_operation_timer_tick();
        }

        mid_combat_startup
    }

    /// Sync player context to effect tracker and shared state so
    /// discipline-scoped effects and profile auto-switching work
    /// immediately (handler missed historical signals from subprocess)
    fn sync_player_context(
        &self,
        session: &ParsingSession,
        player_id: i64,
        discipline_id: i64,
        name: IStr,
        area_id: i64,
        difficulty_id: i64,
    ) {
        if let Some(tracker) = session.effect_tracker()
            && let Ok(mut tracker) = tracker.lock()
        {
            tracker.set_player_context(player_id, discipline_id);
        }
        self.shared.last_player_id.store(player_id, Ordering::SeqCst);
        let Some(discipline) = Discipline::from_guid(discipline_id) else {
            return;
        };
        let role = discipline.role();
        self.shared.last_player_role.store(role.to_u8(), Ordering::SeqCst);
        // Pick the profile now: the signals that normally drive
        // auto-switching were consumed by the subprocess, so a change
        // while the app was closed would otherwise keep the wrong profile
        // until the next area transition. Idempotent (skips if already
        // active) and gated on is_live_tailing, so historical opens never switch.
        // A file without an area yet (disconnect log) waits for its AreaEntered.
        if area_id != 0 {
            let (instance, group_size) = instance_context(area_id, difficulty_id);
            let context = ProfileContext {
                character: resolve(name).to_string(),
                instance,
                group_size,
                role,
            };
            // The live handler starts from it, so the next pull doesn't re-decide
            *self.shared.profile_context.locked() = Some(context.clone());
            let _ = self.cmd_tx.try_send(ServiceCommand::AutoSwitchProfile { context });
        }
    }
}

/// Continue the encounter ids where the worker left off
fn resume_encounter(cache: &mut SessionCache, parse_result: &ParseWorkerOutput, encounters_dir: &Path) {
    // Check if there's an incomplete encounter (parquet file exists but no summary)
    // If so, we'll continue with that encounter ID instead of creating a new one
    let incomplete_encounter_exists = encounters_dir
        .join(baras_core::storage::encounter_filename(
            parse_result.encounter_count as u32,
        ))
        .exists();

    if !incomplete_encounter_exists {
        // All encounters were finalized
        // Set next ID to continue from where subprocess left off
        cache.set_next_encounter_id(parse_result.encounter_count as u64);

        // Create fresh encounter with correct area context
        cache.push_new_encounter();
        return;
    }

    // There's an incomplete encounter written to parquet
    // Continue with the same encounter ID but increment next_encounter_id
    // so the next encounter after this one has the correct ID
    cache.set_next_encounter_id(parse_result.encounter_count as u64 + 1);

    // Don't call push_new_encounter() - we'll continue accumulating
    // to the existing encounter (ID 0) and it will be written with the correct ID
    // Update the current encounter's area context
    let difficulty = Difficulty::from_difficulty_id(cache.current_area.difficulty_id);
    let area_id = if cache.current_area.area_id != 0 {
        Some(cache.current_area.area_id)
    } else {
        None
    };
    let area_name = if cache.current_area.area_name.is_empty() {
        None
    } else {
        Some(cache.current_area.area_name.clone())
    };
    let area_entered_line = cache.current_area.entered_at_line;

    let enc = cache.current_encounter_mut();
    enc.id = parse_result.encounter_count as u64;
    enc.ident.set_difficulty(difficulty);
    enc.ident.set_area(area_id, area_name, area_entered_line);
}

/// Historical opens: the worker rewinds end_pos so live tailing can replay an
/// encounter left open at EOF (e.g. logged out mid-warzone). Live mode wants that
/// replay; a historical file must not tick like live combat, so consume the tail
/// here and close the encounter at its last event.
fn consume_handoff_tail(session: &mut ParsingSession, reader: &Reader, parse_result: &ParseWorkerOutput) {
    let session_date = session.game_session_date.unwrap_or_default();
    match reader.read_log_file_streaming_from(session_date, parse_result.end_pos, parse_result.line_count, |event| {
        session.process_event(event)
    }) {
        Ok((eof_pos, next_line, event_count)) => {
            session.current_byte = Some(eof_pos);
            session.current_line = Some(next_line);
            if event_count > 0 {
                info!(event_count, "Consumed handoff tail for historical open");
            }
        }
        Err(e) => {
            warn!(error = %e, "Failed to consume handoff tail");
        }
    }
    session.finalize_open_encounter();
}

/// Alerts at or before the file's last line at open (e.g. an encounter the
/// worker rewound for replay) must not fire. Game time, read before the
/// tail task starts: comparing against the OS clock breaks when the game's
/// clock differs (e.g. a Wine/Proton timezone mismatch). The worker path
/// processes no events in-session, so fall back to the file's last line.
async fn stale_alert_cutoff(session: &Arc<RwLock<ParsingSession>>, path: &Path) -> chrono::NaiveDateTime {
    let cutoff = {
        let session_guard = session.read().await;
        session_guard
            .last_event_time
            .or_else(|| {
                let session_date = session_guard.game_session_date.unwrap_or_default();
                baras_core::context::extract_last_event_time(path, session_date)
                    .ok()
                    .flatten()
            })
            .unwrap_or(chrono::NaiveDateTime::MIN)
    };

    // The file's last line is as old as the file's last write: without this
    // the lines replayed below would count as happening now, and effects
    // from a session that ended hours ago would show as active.
    if cutoff != chrono::NaiveDateTime::MIN
        && let Ok(age) = std::fs::metadata(path)
            .and_then(|m| m.modified())
            .map(|t| t.elapsed().unwrap_or_default())
        && let Ok(age) = chrono::Duration::from_std(age)
    {
        session.read().await.set_effects_opened_at(cutoff, age);
    }
    cutoff
}

// ─────────────────────────────────────────────────────────────────────────────
// Session Tasks
// ─────────────────────────────────────────────────────────────────────────────

/// Watch the file for new lines. The tail loop is "immortal": it only exits via
/// task abort or initialization failure
async fn tail_loop(reader: Reader, path: PathBuf) {
    match reader.tail_log_file().await {
        Ok(()) => {
            // This is unreachable in normal operation since the loop is immortal
            // Only happens if task is aborted
            debug!(path = %path.display(), "Tail task ended");
        }
        Err(e) => {
            // Initialization failed (couldn't open file, seek, etc.)
            error!(
                error = %e,
                path = %path.display(),
                "Tail task failed to initialize"
            );
        }
    }
}

/// Signal-driven metrics: one update per trigger, polled while in combat
async fn metrics_loop(
    shared: Arc<SharedState>,
    overlay_tx: mpsc::Sender<OverlayUpdate>,
    mut trigger_rx: mpsc::Receiver<MetricsTrigger>,
) {
    loop {
        // Check for triggers with timeout to allow task cancellation
        let trigger = tokio::time::timeout(std::time::Duration::from_millis(100), trigger_rx.recv()).await;

        let trigger = match trigger {
            Ok(Some(t)) => t,
            Ok(None) => break,  // Channel closed
            Err(_) => continue, // Timeout - check again
        };

        // Calculate and send unified combat data
        if let Some(data) = calculate_combat_data(&shared).await
            && !data.metrics.is_empty()
        {
            let _ = overlay_tx.try_send(OverlayUpdate::DataUpdated(data));
        }

        // For CombatStarted, start polling during combat
        if matches!(trigger, MetricsTrigger::CombatStarted) {
            // Poll during active combat
            while shared.in_combat.load(Ordering::SeqCst) {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;

                if let Some(data) = calculate_combat_data(&shared).await
                    && !data.metrics.is_empty()
                {
                    let _ = overlay_tx.try_send(OverlayUpdate::DataUpdated(data));
                }
            }
        }
    }
}
