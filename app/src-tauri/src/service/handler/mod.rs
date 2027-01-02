mod config;
mod library;
mod notes;
mod pull_history;
mod raid;
mod session;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::sync::mpsc;

use baras_types::history::OpenOutcome;
use baras_types::{FolderProblem, OverlayType};
use tauri::{AppHandle, Emitter};

use crate::service::ServiceCommand;
use crate::state::MutexExt;
use crate::state::SharedState;

#[derive(Clone)]
pub struct ServiceHandle {
    pub cmd_tx: mpsc::UnboundedSender<ServiceCommand>,
    pub shared: Arc<SharedState>,
    pub app_handle: AppHandle,
}

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // Tailing Operations
    // ─────────────────────────────────────────────────────────────────────────

    pub fn is_watching(&self) -> bool {
        self.shared.watching.load(Ordering::SeqCst)
    }

    pub fn folder_problem(&self) -> Option<FolderProblem> {
        self.shared.folder_problem.locked().clone()
    }

    async fn active_file_path(&self) -> Option<PathBuf> {
        self.shared.read_session(|session| session.path().to_path_buf()).await
    }

    pub async fn active_file(&self) -> Option<String> {
        let path = self.active_file_path().await;
        Some(path.map_or_else(|| "None".to_string(), |p| p.to_string_lossy().into_owned()))
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Timer Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Clears the definition caches now, so a read right after an edit never sees the queued reload pending
    pub async fn reload_timer_definitions(&self) -> Result<(), String> {
        self.shared.clear_definition_caches();
        self.send(ServiceCommand::ReloadTimerDefinitions)
    }

    pub async fn reload_effect_definitions(&self) -> Result<(), String> {
        self.send(ServiceCommand::ReloadEffectDefinitions)
    }

    // ─────────────────────────────────────────────────────────────────────────
    // File Browser Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// `Ok(false)` when the same file is already queued or being parsed, so the click is a no-op.
    pub async fn open_historical_file(
        &self,
        path: PathBuf,
        select_encounter: Option<u64>,
    ) -> Result<OpenOutcome, String> {
        if self.shared.pending_opens.locked().contains(&path) {
            return Ok(OpenOutcome::AlreadyParsing);
        }
        // A pull of the log already loaded (historical or live): just focus it.
        // Whole-log opens still re-parse, since only the select event switches tabs.
        if let Some(id) = select_encounter
            && self.active_file_path().await.as_ref() == Some(&path)
        {
            self.show_fight_on_overlays(Some(id)).await;
            let _ = self.app_handle.emit("select-encounter", id);
            return Ok(OpenOutcome::AlreadyOpen);
        }
        if !self.shared.pending_opens.locked().insert(path.clone()) {
            return Ok(OpenOutcome::AlreadyParsing);
        }
        self.cmd_tx
            .send(ServiceCommand::OpenHistoricalFile { path, select_encounter })
            .map(|()| OpenOutcome::Parsing)
            .map_err(|e| e.to_string())
    }

    pub async fn resume_live_tailing(&self) -> Result<(), String> {
        self.send(ServiceCommand::ResumeLiveTailing)
    }

    pub fn is_live_tailing(&self) -> bool {
        self.shared.is_live_tailing.load(Ordering::SeqCst)
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Overlay Status Flags (for skipping work in effects loop)
    // ─────────────────────────────────────────────────────────────────────────

    pub fn sync_overlay_active(&self, running: impl Fn(OverlayType) -> bool) {
        self.shared
            .set_active_overlays(OverlayType::all().filter(|&kind| running(kind)));
    }

    /// When the user shows the overlay or turns it off, never on a hide (the reload resets a running pull)
    pub fn set_board_models(&self, wanted: bool) {
        if self.shared.boss_board_enabled.swap(wanted, Ordering::SeqCst) != wanted {
            let _ = self.cmd_tx.send(ServiceCommand::ApplyEngineSettings);
        }
    }

    pub fn set_rearrange_mode(&self, enabled: bool) {
        self.shared.rearrange_mode.store(enabled, Ordering::SeqCst);
    }

    pub fn emit_overlay_status_changed(&self) {
        let _ = self.app_handle.emit("overlay-status-changed", ());
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Operation Timer
    // ─────────────────────────────────────────────────────────────────────────

    pub async fn start_operation_timer(&self) -> Result<(), String> {
        self.send(ServiceCommand::StartOperationTimer)
    }

    pub async fn stop_operation_timer(&self) -> Result<(), String> {
        self.send(ServiceCommand::StopOperationTimer)
    }

    pub async fn reset_operation_timer(&self) -> Result<(), String> {
        self.send(ServiceCommand::ResetOperationTimer)
    }

    pub async fn is_operation_timer_running(&self) -> bool {
        match self.shared.session.read().await.as_ref() {
            Some(session) => session.read().await.run_timer().is_running(),
            None => false,
        }
    }
}
