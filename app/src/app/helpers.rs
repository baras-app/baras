//! Free helper functions used by the App shell.

use dioxus::prelude::*;
use std::collections::HashSet;

use crate::api;
use crate::components::{ToastSeverity, use_toast};
use crate::types::AppConfig;

/// Persist one settings change as it is made; a failure is the only feedback.
/// Call from an event handler.
pub(super) fn save_setting(what: &'static str, change: impl FnOnce(&mut AppConfig) + 'static) {
    let mut toast = use_toast();
    spawn(async move {
        if let Err(err) = api::patch_config(change).await {
            toast.show(format!("Failed to save {what}: {err}"), ToastSeverity::Normal);
        }
    });
}

/// WASM cannot cfg on the host OS, so ask the webview instead.
pub(super) fn is_macos() -> bool {
    web_sys::window()
        .map(|w| w.navigator().user_agent().unwrap_or_default().contains("Macintosh"))
        .unwrap_or(false)
}

pub(super) fn is_linux() -> bool {
    web_sys::window()
        .map(|w| w.navigator().user_agent().unwrap_or_default().contains("Linux"))
        .unwrap_or(false)
}

// ─────────────────────────────────────────────────────────────────────────────
// Parsely Guild Helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Persist guild fields (`guilds` + `selected_guild`) to the config without
/// touching unrelated parsely settings. Used by add/remove handlers so the
/// chip list stays in sync with what the upload modal sees.
pub(super) fn save_parsely_guild_fields(guilds: Vec<String>, selected: Option<String>) {
    save_setting("guilds", move |cfg| {
        cfg.parsely.guilds = guilds;
        cfg.parsely.selected_guild = selected;
    });
}

/// Add the trimmed guild input to the list and persist guild fields to config.
/// No-op if the input is empty or already present.
pub(super) fn add_parsely_guild(
    mut input: Signal<String>,
    mut guilds: Signal<Vec<String>>,
    mut selected: Signal<Option<String>>,
) {
    let trimmed = input.read().trim().to_string();
    if trimmed.is_empty() || guilds.read().iter().any(|g| g == &trimmed) {
        return;
    }
    guilds.write().push(trimmed.clone());
    if selected.read().is_none() {
        selected.set(Some(trimmed));
    }
    input.set(String::new());

    save_parsely_guild_fields(guilds.read().clone(), selected.read().clone());
}

// ─────────────────────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────────────────────

pub(super) fn set_overlay_enabled(overlays_enabled: &mut Signal<HashSet<String>>, key: &str, on: bool) {
    let mut set = overlays_enabled.write();
    if on {
        set.insert(key.to_string());
    } else {
        set.remove(key);
    }
}
