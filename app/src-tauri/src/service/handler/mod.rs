//! Service handle for communicating with the combat service
//!
//! Provides async methods for Tauri commands to interact with the background service.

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

use baras_types::OverlayType;
use baras_types::history::OpenOutcome;
use tauri::{AppHandle, Emitter};

use crate::service::ServiceCommand;
use crate::state::MutexExt;
use crate::state::SharedState;

/// Handle to communicate with the combat service and query state
#[derive(Clone)]
pub struct ServiceHandle {
    pub cmd_tx: mpsc::Sender<ServiceCommand>,
    pub shared: Arc<SharedState>,
    pub app_handle: AppHandle,
}

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // Tailing Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Check if directory watcher is active
    pub fn is_watching(&self) -> bool {
        self.shared.watching.load(Ordering::SeqCst)
    }

    async fn active_file_path(&self) -> Option<PathBuf> {
        let guard = self.shared.session.read().await;
        let session = guard.as_ref()?;
        session.read().await.active_file.clone()
    }

    pub async fn active_file(&self) -> Option<String> {
        self.shared
            .with_session(|session| session.active_file.as_ref().map(|p| p.to_string_lossy().to_string()))
            .await
            .unwrap_or(Some("None".to_string()))
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Timer Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Reload timer/boss definitions from disk and update active session
    pub async fn reload_timer_definitions(&self) -> Result<(), String> {
        self.send(ServiceCommand::ReloadTimerDefinitions).await
    }

    /// Reload effect definitions from disk and update active session
    pub async fn reload_effect_definitions(&self) -> Result<(), String> {
        self.send(ServiceCommand::ReloadEffectDefinitions).await
    }

    // ─────────────────────────────────────────────────────────────────────────
    // File Browser Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Open a historical file (pauses live tailing)
    /// Queue a historical open. Returns `Ok(false)` when the same file is
    /// already queued or being parsed, so the click is a no-op.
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
            let _ = self.app_handle.emit("select-encounter", id);
            return Ok(OpenOutcome::AlreadyOpen);
        }
        if !self.shared.pending_opens.locked().insert(path.clone()) {
            return Ok(OpenOutcome::AlreadyParsing);
        }
        self.cmd_tx
            .send(ServiceCommand::OpenHistoricalFile { path, select_encounter })
            .await
            .map(|()| OpenOutcome::Parsing)
            .map_err(|e| e.to_string())
    }

    /// Resume live tailing (switch to newest file)
    pub async fn resume_live_tailing(&self) -> Result<(), String> {
        self.send(ServiceCommand::ResumeLiveTailing).await
    }

    /// Check if in live tailing mode
    pub fn is_live_tailing(&self) -> bool {
        self.shared.is_live_tailing.load(Ordering::SeqCst)
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Overlay Status Flags (for skipping work in effects loop)
    // ─────────────────────────────────────────────────────────────────────────

    /// Record which overlays are running, so the effects loop computes only what is shown
    pub fn sync_overlay_active(&self, running: impl Fn(OverlayType) -> bool) {
        self.shared
            .set_active_overlays(OverlayType::all().filter(|&kind| running(kind)));
    }

    /// Load or drop the Boss Priority board NPCs' models: when the user shows the overlay
    /// or turns it off, never on a hide (the reload resets a running pull)
    pub fn set_board_models(&self, wanted: bool) {
        if self.shared.boss_board_enabled.swap(wanted, Ordering::SeqCst) != wanted {
            let _ = self.cmd_tx.try_send(ServiceCommand::ReloadTimerDefinitions);
        }
    }

    /// Set rearrange mode flag (for rendering loop to bypass gates)
    pub fn set_rearrange_mode(&self, enabled: bool) {
        self.shared.rearrange_mode.store(enabled, Ordering::SeqCst);
    }

    /// Emit overlay status changed event to notify frontend UI
    /// Called when visibility, move mode, or rearrange mode changes
    pub fn emit_overlay_status_changed(&self) {
        let _ = self.app_handle.emit("overlay-status-changed", ());
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Operation Timer
    // ─────────────────────────────────────────────────────────────────────────

    /// Start the operation timer manually
    pub async fn start_operation_timer(&self) -> Result<(), String> {
        self.send(ServiceCommand::StartOperationTimer).await
    }

    /// Stop the operation timer
    pub async fn stop_operation_timer(&self) -> Result<(), String> {
        self.send(ServiceCommand::StopOperationTimer).await
    }

    /// Reset the operation timer
    pub async fn reset_operation_timer(&self) -> Result<(), String> {
        self.send(ServiceCommand::ResetOperationTimer).await
    }

    /// Check if the operation timer is currently running
    pub fn is_operation_timer_running(&self) -> bool {
        self.shared
            .operation_timer
            .lock()
            .map(|t| t.is_running())
            .unwrap_or(false)
    }
}
