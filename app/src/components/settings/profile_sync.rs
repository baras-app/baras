use std::collections::HashSet;

use dioxus::prelude::*;

use super::draft::ProfileSwitchGuard;
use crate::api;
use crate::components::{ToastManager, ToastSeverity};
use crate::types::{OverlaySettings, OverlayStatus};

#[derive(Clone, Copy, PartialEq)]
pub struct OverlayStatusSignals {
    pub enabled: Signal<HashSet<String>>,
    pub visible: Signal<bool>,
    pub move_mode: Signal<bool>,
    pub rearrange_mode: Signal<bool>,
    pub auto_hidden: Signal<bool>,
    pub raid_auto_hidden: Signal<bool>,
    pub offscreen: Signal<Vec<String>>,
}

impl OverlayStatusSignals {
    pub fn apply(mut self, status: OverlayStatus) {
        // try_write: also called from Tauri event callbacks, outside the Dioxus runtime
        let _ = self.visible.try_write().map(|mut w| *w = status.overlays_visible);
        let _ = self.move_mode.try_write().map(|mut w| *w = status.move_mode);
        let _ = self.rearrange_mode.try_write().map(|mut w| *w = status.rearrange_mode);
        let _ = self.auto_hidden.try_write().map(|mut w| *w = status.auto_hidden);
        let _ = self
            .raid_auto_hidden
            .try_write()
            .map(|mut w| *w = status.raid_auto_hidden);
        let _ = self.offscreen.try_write().map(|mut w| *w = status.offscreen);
        let _ = self.enabled.try_write().map(|mut w| *w = status.enabled);
    }

    pub async fn refresh(self) {
        if let Some(status) = api::get_overlay_status().await {
            self.apply(status);
        }
    }
}

/// Provided by the app so the header, the profiles section and the auto-switch listener reload the same state
#[derive(Clone, Copy, PartialEq)]
pub struct ProfileSync {
    pub settings: Signal<OverlaySettings>,
    pub profile_names: Signal<Vec<String>>,
    pub active_profile: Signal<Option<String>>,
    /// The profile open in the editor
    pub editing: Signal<Option<String>>,
    pub status: OverlayStatusSignals,
}

impl ProfileSync {
    /// Asks first when unsaved style edits would be lost. An open editor moves along to the new profile
    pub fn switch_to(self, name: String, guard: ProfileSwitchGuard, mut toast: ToastManager) {
        let mut active_profile = self.active_profile;
        let mut editing = self.editing;
        guard.confirm(move |_| {
            let name = name.clone();
            let previous = active_profile();
            active_profile.set(Some(name.clone()));
            if editing.peek().is_some() {
                editing.set(Some(name.clone()));
            }
            spawn(async move {
                if let Err(err) = api::load_profile(&name).await {
                    active_profile.set(previous);
                    toast.show(format!("Failed to load profile: {err}"), ToastSeverity::Normal);
                } else {
                    self.reload().await;
                }
            });
        });
    }

    /// For edits that leave the open layout alone: unsaved style edits stay
    pub async fn reload_names(mut self) {
        self.profile_names.set(api::get_profile_names().await);
        self.active_profile.set(api::get_active_profile().await);
    }

    /// The settings panel's draft follows `settings`
    pub async fn reload(mut self) {
        let names = api::get_profile_names().await;
        let active = api::get_active_profile().await;
        let _ = self.profile_names.try_write().map(|mut w| *w = names);
        let _ = self.active_profile.try_write().map(|mut w| *w = active);
        if let Some(cfg) = api::get_config().await {
            let _ = self.settings.try_write().map(|mut w| *w = cfg.overlay_settings);
        }
        self.status.refresh().await;
    }
}
