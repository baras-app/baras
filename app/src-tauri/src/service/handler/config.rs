use baras_core::config::AppConfigExt;
use baras_types::events;
use baras_types::{AppConfig, ConfigEdit, OverlayBehavior};
use tauri::{Emitter, Manager};

use crate::overlay::{OverlayManager, SharedOverlayState};
use crate::service::ServiceCommand;
use crate::state::MutexExt;

use super::ServiceHandle;

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // Configuration
    // ─────────────────────────────────────────────────────────────────────────

    pub async fn config(&self) -> AppConfig {
        self.shared.config.read().await.clone()
    }

    /// What the page changed, minus the fields the backend owns
    pub async fn update_config(&self, edit: ConfigEdit) -> Result<(), String> {
        self.edit_config(|config| {
            *config = edit.apply(config)?;
            Ok(())
        })
        .await
    }

    /// The one way to change the config: edit under the lock, save, then apply what changed. A failed
    /// save keeps the edit in memory and returns the error.
    pub async fn edit_config<R>(&self, edit: impl FnOnce(&mut AppConfig) -> Result<R, String>) -> Result<R, String> {
        let (old, new, out, saved) = {
            let mut current = self.shared.config.write().await;
            let mut new = current.clone();
            let out = edit(&mut new)?;
            let saved = new.save();
            let old = std::mem::replace(&mut *current, new.clone());
            (old, new, out, saved)
        };
        self.apply_changes(&old, &new).await?;
        // The frontend's copy of the config follows this, whoever made the edit
        let _ = self.app_handle.emit(events::CONFIG_CHANGED, &new);
        saved.map_err(|e| format!("Failed to save settings: {e}"))?;
        Ok(out)
    }

    pub async fn set_config(&self, edit: impl FnOnce(&mut AppConfig)) -> Result<(), String> {
        self.edit_config(|config| {
            edit(config);
            Ok(())
        })
        .await
    }

    pub async fn load_profile(&self, name: &str) -> Result<(), String> {
        self.edit_config(|config| config.load_profile(name).map_err(|e| e.to_string()))
            .await?;

        let overlay_state = self.app_handle.state::<SharedOverlayState>();
        if let Ok(mut state) = overlay_state.lock() {
            state.move_mode = false;
            state.placed.clear();
        }
        self.set_rearrange_mode(false);

        // No flush: the new profile's positions apply as-is.
        OverlayManager::refresh_settings(&overlay_state, self, false).await?;
        Ok(())
    }

    /// Run after the lock is released
    async fn apply_changes(&self, old: &AppConfig, new: &AppConfig) -> Result<(), String> {
        crate::service::apply_runtime_settings(new);

        let new_slots = new.overlay_settings.raid_overlay.total_slots();
        if new_slots != old.overlay_settings.raid_overlay.total_slots() {
            self.shared.raid_registry.locked().set_max_slots(new_slots);
        }

        if old.alacrity_percent != new.alacrity_percent
            || old.latency_ms != new.latency_ms
            || old.timer_display != new.timer_display
        {
            self.shared.apply_engine_settings(None).await;
        }

        let (old_behavior, new_behavior) = (&old.overlay_behavior, &new.overlay_behavior);
        let hides = |b: &OverlayBehavior| {
            (
                b.hide_when_not_live,
                b.hide_during_conversations,
                b.hide_out_of_combat,
                b.hide_out_of_combat_secs,
                b.keep_out_of_combat.clone(),
            )
        };
        if hides(old_behavior) != hides(new_behavior) {
            let overlay_state = self.app_handle.state::<SharedOverlayState>();
            OverlayManager::reconcile_auto_hide(&overlay_state, self).await;
        }
        if old_behavior.follow_data_explorer && !new_behavior.follow_data_explorer {
            self.show_fight_on_overlays(None).await;
        }
        if old.log_directory != new.log_directory {
            self.send(ServiceCommand::DirectoryChanged)?;
        }
        Ok(())
    }

    pub(super) fn send(&self, cmd: ServiceCommand) -> Result<(), String> {
        self.cmd_tx.send(cmd).map_err(|e| e.to_string())
    }
}
