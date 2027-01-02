use std::collections::HashSet;

use dioxus::prelude::*;

use crate::api;
use crate::types::{OverlaySettings, OverlayStatus, OverlayType};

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
    pub fn any_enabled(&self) -> bool {
        let enabled = self.enabled.read();
        OverlayType::all().any(|kind| enabled.contains(kind.config_key()))
    }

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

/// Provided by the app so the header, Profiles page and auto-switch listener reload the same state
#[derive(Clone, Copy, PartialEq)]
pub struct ProfileSync {
    pub settings: Signal<OverlaySettings>,
    pub profile_names: Signal<Vec<String>>,
    pub active_profile: Signal<Option<String>>,
    pub status: OverlayStatusSignals,
}

impl ProfileSync {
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
