use dioxus::prelude::*;

use crate::state::Config;
use std::collections::HashSet;

use crate::types::AppConfig;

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

pub(super) fn add_parsely_guild(mut input: Signal<String>, config: Signal<AppConfig>) {
    let name = input.read().trim().to_string();
    if name.is_empty() || config.read().parsely.guilds.contains(&name) {
        return;
    }
    input.set(String::new());
    Config::save("guilds", move |cfg| {
        let p = &mut cfg.parsely;
        if !p.guilds.contains(&name) {
            p.guilds.push(name.clone());
        }
        if p.selected_guild.is_none() {
            p.selected_guild = Some(name);
        }
    });
}

pub(super) fn remove_parsely_guild(name: String) {
    Config::save("guilds", move |cfg| {
        let p = &mut cfg.parsely;
        p.guilds.retain(|g| *g != name);
        if !p.selected_guild.as_ref().is_some_and(|s| p.guilds.contains(s)) {
            p.selected_guild = p.guilds.first().cloned();
        }
    });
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
