mod app_signals;
mod archive_move;
mod boss_health;
mod characters;
mod cleanup;
mod combat_data;
pub mod compare;
mod definitions;
pub use definitions::TIMER_PREFS_NOTICE;
mod cues;
#[cfg(debug_assertions)]
mod dev_worker;
mod directory;
mod dummy_parse;
mod effect_data;
mod effects_loop;
mod fight_record;
mod handler;
mod history;
mod info;
mod live_session;
mod log_loop;
mod log_reader;
pub mod map_store;
mod operation_timer;
mod outgoing;
mod overlay_frame;
pub mod parsely_ratings;
mod player_icons;
pub(crate) mod process_monitor;
mod pull_files;
mod query;
mod raid_detection;
mod raid_frames;
mod summary_card;
mod tailing;
mod timer_data;
mod user_effects;
mod watcher;

use crate::mailbox;
use crate::state::SharedState;
pub use crate::state::{RaidSlotRegistry, RegisteredPlayer};
use baras_types::events;
pub use combat_data::CombatData;
use combat_data::{calculate_combat_data, send_combat_data};
pub(crate) use definitions::{load_bundled_effects, talent_trees};
pub use fight_record::FightRecord;
pub use handler::*;
pub use info::{AreaVisitInfo, LogFileInfo, SessionInfo};
pub use live_session::LiveSession;
pub use query::NoAnswer;
pub(crate) use raid_frames::build_raid_frame_data;
use std::mem::{Discriminant, discriminant};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;
pub(crate) use user_effects::{edit_user_effects, load_user_effects};
use watcher::LOG_RESCAN_INTERVAL;

use baras_core::config::AppConfigExt;
use baras_engine::effects::DefinitionSet;
pub use baras_engine::fight::metrics::IncomingDamageRow;
use baras_engine::log::{LogEntry, LogIndex};
use baras_engine::{Cue, Encounters, RunTimer};
use baras_overlay::{NotesData, OverlayData};
use baras_types::AppConfig;

use crate::audio::{AudioEvent, AudioSender, AudioService};
use crate::state::MutexExt;
use tracing::{debug, info, warn};

// ─────────────────────────────────────────────────────────────────────────────
// Service Commands
// ─────────────────────────────────────────────────────────────────────────────

pub enum ServiceCommand {
    /// The log folder can be read, and this is its newest log
    FolderListed(PathBuf, LogIndex),
    FileDetected(PathBuf),
    FileModified(PathBuf),
    FileRemoved(PathBuf),
    /// The open log got shorter, or another file took its place
    LogReplaced(PathBuf),
    DirectoryChanged,
    ReloadTimerDefinitions,
    ReloadEffectDefinitions,
    ApplyEngineSettings,
    /// `select_encounter`: the encounter id the Data Explorer focuses once the file has loaded
    OpenHistoricalFile {
        path: PathBuf,
        select_encounter: Option<u64>,
    },
    ResumeLiveTailing,
    /// Another fight was picked for the overlays
    RefreshCombatData,
    RefreshRaidFrames,
    SendNotesToOverlay(NotesData),
    /// Definitions are already installed
    AreaChanged(i64),
    /// Triggered on first live event
    StartProcessMonitor,
    ShowOperationTimer,
    StartOperationTimer,
    StopOperationTimer,
    ResetOperationTimer,
    AutoSwitchProfile {
        context: baras_types::ProfileContext,
    },
    ApplyAlacrityPreset,
}

#[derive(Debug, Clone)]
pub enum OverlayUpdate {
    CombatEnded,
    Data(OverlayData),
    DataUpdated(CombatData),
    AlertsFired(Vec<Cue>),
    OperationTimerUpdated(baras_overlay::OperationTimerData),
    AbilityCast { ability_id: u64, name: String },
    ClearAllData,
    AutoHideInputChanged,
}

impl mailbox::Queued for OverlayUpdate {
    type Slot = (Discriminant<OverlayUpdate>, Option<Discriminant<OverlayData>>);

    fn slot(&self) -> Option<Self::Slot> {
        let data = match self {
            Self::Data(data) => Some(crate::overlay::snapshot_slot(data)?),
            Self::DataUpdated(_) | Self::OperationTimerUpdated(_) | Self::AutoHideInputChanged => None,
            Self::CombatEnded | Self::AlertsFired(_) | Self::AbilityCast { .. } | Self::ClearAllData => return None,
        };
        Some((discriminant(self), data))
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Signal Handler
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
pub enum MetricsTrigger {
    CombatStarted,
    CombatEnded,
    InitialLoad,
}

pub use baras_types::SessionEvent;

// ─────────────────────────────────────────────────────────────────────────────
// Combat Service
// ─────────────────────────────────────────────────────────────────────────────

pub struct CombatService {
    app_handle: AppHandle,
    shared: Arc<SharedState>,
    overlay_tx: mailbox::Sender<OverlayUpdate>,
    audio_tx: AudioSender,
    cmd_rx: mpsc::UnboundedReceiver<ServiceCommand>,
    cmd_tx: mpsc::UnboundedSender<ServiceCommand>,
    tail_handle: Option<tokio::task::JoinHandle<()>>,
    writer_handle: Option<tokio::task::JoinHandle<()>>,
    directory_handle: Option<tokio::task::JoinHandle<()>>,
    metrics_handle: Option<tokio::task::JoinHandle<()>>,
    effects_handle: Option<tokio::task::JoinHandle<()>>,
    definitions: DefinitionSet,
    encounters: Encounters,
    /// Those of `encounters`, for the log indexer
    area_index: Arc<baras_engine::dsl::AreaIndex>,
    icon_cache: Option<Arc<baras_overlay::icons::IconCache>>,
    pending_file: Option<PathBuf>,
    /// Active only while `pending_file` is `Some`: works around OS event coalescing (Windows may merge
    /// Create+Modify into a single Create).
    pending_file_interval: Option<tokio::time::Interval>,
    process_monitor_handle: Option<tokio::task::JoinHandle<()>>,
    shown_operation_timer: baras_overlay::OperationTimerData,
    /// The history scan of the start waits until the log folder can be read
    startup_scan_due: bool,
}

impl CombatService {
    pub fn new(
        app_handle: AppHandle,
        overlay_tx: mailbox::Sender<OverlayUpdate>,
        audio_tx: AudioSender,
        audio_rx: mpsc::Receiver<AudioEvent>,
    ) -> (Self, ServiceHandle, Option<Arc<baras_overlay::icons::IconCache>>) {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();

        let config = AppConfig::load();
        apply_runtime_settings(&config);
        // Set before anything lists the archives
        baras_core::library::set_archive_dir(config.archive_directory.as_deref().map(PathBuf::from));

        let definitions = Self::load_effect_definitions(&app_handle);

        let encounters = Self::load_encounters(&app_handle);
        let area_index = Arc::new(encounters.areas().clone());

        let shared = Arc::new(SharedState::new(config));
        *shared.talents.locked() = Self::load_talents(&app_handle);

        let user_sounds_dir = baras_core::paths::user_sounds_dir();
        let bundled_sounds_dir = crate::audio::resolve_bundled_sounds_dir(&app_handle);
        let audio_service = AudioService::new(audio_rx, shared.clone(), user_sounds_dir, bundled_sounds_dir);
        tauri::async_runtime::spawn(audio_service.run());

        let icon_cache = Self::init_icon_cache(&app_handle);

        let service = Self {
            app_handle: app_handle.clone(),
            shared: shared.clone(),
            overlay_tx,
            audio_tx,
            cmd_rx,
            cmd_tx: cmd_tx.clone(),
            tail_handle: None,
            writer_handle: None,
            directory_handle: None,
            metrics_handle: None,
            effects_handle: None,
            definitions,
            encounters,
            area_index,
            icon_cache,
            pending_file: None,
            pending_file_interval: None,
            process_monitor_handle: None,
            shown_operation_timer: Default::default(),
            startup_scan_due: true,
        };

        let handle = ServiceHandle {
            cmd_tx,
            shared: shared.clone(),
            app_handle: app_handle.clone(),
        };

        let icon_cache_for_router = service.icon_cache.clone();

        (service, handle, icon_cache_for_router)
    }

    pub async fn run(mut self) {
        self.start_watcher(true).await;

        let mut op_timer_interval = tokio::time::interval(std::time::Duration::from_secs(1));
        op_timer_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        let mut rescan_interval = tokio::time::interval(LOG_RESCAN_INTERVAL);
        rescan_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                cmd = self.cmd_rx.recv() => {
                    let Some(cmd) = cmd else { break; };
                    self.handle_command(cmd).await;
                }
                // Fallback for OS event coalescing (Create+Modify merged into one Create)
                _ = async {
                    match self.pending_file_interval {
                        Some(ref mut interval) => interval.tick().await,
                        None => std::future::pending::<tokio::time::Instant>().await,
                    }
                } => {
                    self.check_pending_file().await;
                }
                _ = rescan_interval.tick() => {
                    self.rescan_log_dir().await;
                }
                _ = op_timer_interval.tick() => self.show_operation_timer().await,
            }
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Commands
    // ─────────────────────────────────────────────────────────────────────────

    async fn handle_command(&mut self, cmd: ServiceCommand) {
        match cmd {
            ServiceCommand::FolderListed(dir, index) => self.folder_listed(dir, index).await,
            ServiceCommand::FileDetected(path) => self.file_detected(path).await,
            ServiceCommand::FileModified(path) => self.file_modified(path).await,
            ServiceCommand::FileRemoved(path) => self.file_removed(path).await,
            ServiceCommand::LogReplaced(path) => self.log_replaced(path).await,
            ServiceCommand::DirectoryChanged => self.on_directory_changed().await,
            ServiceCommand::ReloadTimerDefinitions => self.reload_timer_definitions().await,
            ServiceCommand::ReloadEffectDefinitions => self.reload_effect_definitions().await,
            ServiceCommand::ApplyEngineSettings => self.shared.apply_engine_settings(None).await,
            ServiceCommand::OpenHistoricalFile { path, select_encounter } => {
                self.open_historical_file(path, select_encounter).await
            }
            ServiceCommand::ResumeLiveTailing => self.resume_live_tailing().await,
            ServiceCommand::RefreshCombatData => send_combat_data(&self.shared, &self.overlay_tx).await,
            ServiceCommand::RefreshRaidFrames => {
                // true bypasses early-out gates so a clear is reflected
                let data = build_raid_frame_data(&self.shared, true, self.icon_cache.as_ref())
                    .await
                    .unwrap_or_else(|| baras_overlay::RaidFrameData { frames: vec![] });
                self.overlay_tx.send(OverlayUpdate::Data(OverlayData::Raid(data)));
            }
            ServiceCommand::SendNotesToOverlay(notes_data) => {
                self.overlay_tx
                    .send(OverlayUpdate::Data(OverlayData::Notes(notes_data)));
            }
            ServiceCommand::StartProcessMonitor => self.start_process_monitor(),
            ServiceCommand::AreaChanged(area_id) => self.on_area_changed(area_id).await,
            ServiceCommand::ShowOperationTimer => self.show_operation_timer().await,
            ServiceCommand::StartOperationTimer => self.change_operation_timer(RunTimer::start).await,
            ServiceCommand::StopOperationTimer => self.change_operation_timer(RunTimer::pause).await,
            ServiceCommand::ResetOperationTimer => self.change_operation_timer(|timer, _| timer.reset()).await,
            ServiceCommand::ApplyAlacrityPreset => self.apply_alacrity_preset().await,
            ServiceCommand::AutoSwitchProfile { context } => self.auto_switch_profile(context).await,
        }
    }

    async fn open_historical_file(&mut self, path: PathBuf, select_encounter: Option<u64>) {
        self.shared.is_live_tailing.store(false, Ordering::SeqCst);
        let _ = self
            .app_handle
            .emit(events::SESSION_UPDATED, SessionEvent::TailingModeChanged);
        self.overlay_tx.send(OverlayUpdate::AutoHideInputChanged);
        self.show_operation_timer().await;
        let was_in_cloud = {
            let logs = self.shared.logs.read().await;
            logs.folder.get(&path).is_some_and(LogEntry::is_in_cloud)
        };
        // Parse is awaited inline, so "FileLoaded" has fired by now
        self.start_tailing(path.clone()).await;
        if was_in_cloud {
            log_reader::spawn(self.shared.clone(), self.app_handle.clone());
        }
        self.shared.pending_opens.locked().remove(&path);
        if let Some(id) = select_encounter {
            self.app_handle
                .state::<ServiceHandle>()
                .show_fight_on_overlays(Some(id))
                .await;
            let _ = self.app_handle.emit(events::SELECT_ENCOUNTER, id);
        }
    }

    async fn resume_live_tailing(&mut self) {
        self.shared.is_live_tailing.store(true, Ordering::SeqCst);
        let _ = self
            .app_handle
            .emit(events::SESSION_UPDATED, SessionEvent::TailingModeChanged);
        self.overlay_tx.send(OverlayUpdate::AutoHideInputChanged);
        let newest = {
            let logs = self.shared.logs.read().await;
            logs.folder.newest().map(|log| log.path.clone())
        };
        if let Some(path) = newest {
            self.start_tailing(path).await;
        }
    }

    async fn on_area_changed(&self, area_id: i64) {
        let session_guard = self.shared.session.read().await;
        let session = match session_guard.as_ref() {
            Some(session) => Some(session.read().await),
            None => None,
        };
        let Some(bosses) = session.as_ref().and_then(|s| s.area_bosses(area_id)) else {
            self.overlay_tx
                .send(OverlayUpdate::Data(OverlayData::Notes(NotesData::default())));
            return;
        };
        self.send_notes_from_bosses(bosses);
        // Live only: a replayed log enters areas nobody may look at
        if self.shared.is_live_tailing.load(Ordering::SeqCst)
            && self.shared.config.read().await.parsely_percentiles
            && let Some(difficulty) = session.as_ref().and_then(|s| s.area()?.difficulty)
        {
            let paths = bosses
                .iter()
                .filter_map(|b| b.parsely_slug.as_deref())
                .map(|slug| parsely_ratings::boss_table(slug, difficulty))
                .collect();
            let shared = Arc::clone(&self.shared);
            tokio::spawn(async move { shared.parsely_ratings.load_set(paths).await });
        }
    }

    async fn auto_switch_profile(&self, context: baras_types::ProfileContext) {
        // Historical playback must never change the user's active profile
        if !self.shared.is_live_tailing.load(Ordering::SeqCst) {
            debug!(?context, "Ignoring profile auto-switch (not live tailing)");
            return;
        }
        let service_handle = self.app_handle.state::<ServiceHandle>();
        let target = service_handle
            .edit_config(|config| {
                config.last_profile_context = Some(context.clone());
                Ok(baras_core::config::resolve_profile(&config.profiles, &context)
                    .filter(|name| config.active_profile_name.as_deref() != Some(*name))
                    .map(str::to_string))
            })
            .await
            .unwrap_or_else(|e| {
                warn!(error = %e, "Profile context not saved");
                None
            });
        if let Some(profile_name) = target {
            let overlay_state = self.app_handle.state::<crate::overlay::SharedOverlayState>();
            match crate::commands::apply_profile(&profile_name, &service_handle, &overlay_state).await {
                Ok(()) => {
                    info!(?context, profile = profile_name, "Switched the profile");
                    let _ = self.app_handle.emit(events::PROFILE_AUTO_SWITCHED, &profile_name);
                }
                Err(e) => warn!(profile = profile_name, error = %e, "Failed to switch the profile"),
            }
        }
    }
}

/// App-wide settings every overlay thread reads from a global rather than its config
pub(crate) fn apply_runtime_settings(config: &AppConfig) {
    baras_overlay::colors::set_color_vision(&config.display.color_vision);
    baras_overlay::animation::set_enabled(config.overlay_behavior.animations);
    baras_overlay::animation::set_icon_wipe(config.overlay_behavior.icon_wipe);
    crate::overlay::set_overlay_fps(config.overlay_fps);
    crate::tray::set_close_to_tray(config.minimize_to_tray);
}
