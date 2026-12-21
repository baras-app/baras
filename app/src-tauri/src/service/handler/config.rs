//! Configuration

use std::sync::atomic::Ordering;

use baras_core::context::{AppConfig, AppConfigExt};
use tauri::Manager;

use crate::service::ServiceCommand;
use crate::state::MutexExt;

use super::ServiceHandle;

impl ServiceHandle {
    // ─────────────────────────────────────────────────────────────────────────
    // Configuration
    // ─────────────────────────────────────────────────────────────────────────

    /// Get the current configuration
    pub async fn config(&self) -> AppConfig {
        self.shared.config.read().await.clone()
    }

    /// A settings save from the UI: the whole config, minus the fields the backend owns
    pub async fn update_config(&self, mut config: AppConfig) -> Result<(), String> {
        self.set_config(|current| {
            config.keep_backend_owned(current);
            *current = config;
        })
        .await
    }

    /// The one way to change the config: edit the current one under the lock, save,
    /// then apply what changed. A failed save keeps the edit in memory and returns
    /// the error.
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
        saved.map_err(|e| format!("Failed to save settings: {e}"))?;
        Ok(out)
    }

    /// `edit_config` for an edit that cannot fail
    pub async fn set_config(&self, edit: impl FnOnce(&mut AppConfig)) -> Result<(), String> {
        self.edit_config(|config| {
            edit(config);
            Ok(())
        })
        .await
    }

    /// Side effects of a config change, run after the lock is released
    async fn apply_changes(&self, old: &AppConfig, new: &AppConfig) -> Result<(), String> {
        crate::service::apply_runtime_settings(new);

        let new_slots = new.overlay_settings.raid_overlay.total_slots();
        if new_slots != old.overlay_settings.raid_overlay.total_slots() {
            self.shared.raid_registry.locked().set_max_slots(new_slots);
        }

        let alacrity_changed = old.alacrity_percent != new.alacrity_percent;
        let latency_changed = old.latency_ms != new.latency_ms;
        let display_changed = old.timer_display != new.timer_display;
        if (alacrity_changed || latency_changed || display_changed)
            && let Some(session) = self.shared.session.read().await.as_ref()
        {
            let session = session.read().await;
            if alacrity_changed {
                session.set_effect_alacrity(new.alacrity_percent);
            }
            if latency_changed {
                session.set_effect_latency(new.latency_ms);
            }
            if display_changed {
                session.set_timer_display(new.timer_display.clone());
            }
        }

        // Turning dynamic timers on or off swaps the reworked bosses' definitions
        let dynamic = new.timer_display.dynamic_timers;
        if display_changed && self.shared.dynamic_timers.swap(dynamic, Ordering::Relaxed) != dynamic {
            self.send(ServiceCommand::ReloadTimerDefinitions).await?;
        }

        let (old_hide, new_hide) = (&old.overlay_behavior, &new.overlay_behavior);
        if (old_hide.hide_when_not_live, old_hide.hide_during_conversations)
            != (new_hide.hide_when_not_live, new_hide.hide_during_conversations)
        {
            let overlay_state = self.app_handle.state::<crate::overlay::SharedOverlayState>();
            crate::overlay::OverlayManager::reconcile_auto_hide(&overlay_state, self).await;
        }
        if old.log_directory != new.log_directory {
            self.send(ServiceCommand::DirectoryChanged).await?;
        }
        Ok(())
    }

    pub(super) async fn send(&self, cmd: ServiceCommand) -> Result<(), String> {
        self.cmd_tx.send(cmd).await.map_err(|e| e.to_string())
    }
}
