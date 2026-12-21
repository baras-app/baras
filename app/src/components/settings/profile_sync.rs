//! What the app shows of the overlays and profiles, reloaded in one place after
//! anything the backend changes: a profile load, delete or auto-switch.

use std::collections::HashSet;

use dioxus::prelude::*;

use crate::api;
use crate::types::{OverlaySettings, OverlayStatus};

/// The app's overlay toolbar state, as `get_overlay_status` reports it
#[derive(Clone, Copy, PartialEq)]
pub struct OverlayStatusSignals {
    pub enabled: Signal<HashSet<String>>,
    pub visible: Signal<bool>,
    pub move_mode: Signal<bool>,
    pub rearrange_mode: Signal<bool>,
    pub auto_hidden: Signal<bool>,
    pub offscreen: Signal<Vec<String>>,
}

impl OverlayStatusSignals {
    pub fn apply(mut self, status: OverlayStatus) {
        // try_write: also called from Tauri event callbacks, outside the Dioxus runtime
        let _ = self.visible.try_write().map(|mut w| *w = status.overlays_visible);
        let _ = self.move_mode.try_write().map(|mut w| *w = status.move_mode);
        let _ = self.rearrange_mode.try_write().map(|mut w| *w = status.rearrange_mode);
        let _ = self.auto_hidden.try_write().map(|mut w| *w = status.auto_hidden);
        let _ = self.offscreen.try_write().map(|mut w| *w = status.offscreen);
        let _ = self.enabled.try_write().map(|mut w| *w = status.enabled);
    }

    pub async fn refresh(self) {
        if let Some(status) = api::get_overlay_status().await {
            self.apply(status);
        }
    }
}

/// Provided by the app, so the header, the Profiles page and the auto-switch
/// listener all reload the same state after the open profile changes
#[derive(Clone, Copy, PartialEq)]
pub struct ProfileSync {
    pub settings: Signal<OverlaySettings>,
    pub profile_names: Signal<Vec<String>>,
    pub active_profile: Signal<Option<String>>,
    pub status: OverlayStatusSignals,
}

impl ProfileSync {
    /// Reload the profile list, the open profile's settings and the overlay status.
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
