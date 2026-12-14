//! Free helper functions used by the App shell.

use dioxus::prelude::*;
use std::collections::HashSet;

use crate::api;
use crate::components::{ToastSeverity, use_toast};
use crate::types::{AppConfig, OverlayStatus, OverlayType};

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

pub(super) fn apply_status(
    status: OverlayStatus,
    overlays_enabled: &mut Signal<HashSet<String>>,
    overlays_visible: &mut Signal<bool>,
    move_mode: &mut Signal<bool>,
    rearrange_mode: &mut Signal<bool>,
    auto_hidden: &mut Signal<bool>,
    offscreen: &mut Signal<Vec<String>>,
) {
    // try_write: also called from Tauri event callbacks, outside the Dioxus runtime
    let _ = overlays_visible.try_write().map(|mut w| *w = status.overlays_visible);
    let _ = move_mode.try_write().map(|mut w| *w = status.move_mode);
    let _ = rearrange_mode.try_write().map(|mut w| *w = status.rearrange_mode);
    let _ = auto_hidden.try_write().map(|mut w| *w = status.auto_hidden);
    let _ = offscreen.try_write().map(|mut w| *w = status.offscreen);
    let _ = overlays_enabled.try_write().map(|mut w| *w = status.enabled);
}

pub(super) fn set_overlay_enabled(overlays_enabled: &mut Signal<HashSet<String>>, key: &str, on: bool) {
    let mut set = overlays_enabled.write();
    if on {
        set.insert(key.to_string());
    } else {
        set.remove(key);
    }
}

/// One toggle on the Overlays page
pub(super) struct OverlayDef {
    pub kind: OverlayType,
    /// Config key; also the settings tab unless `has_settings` is false
    pub key: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub title: &'static str,
    pub has_settings: bool,
}

const fn overlay(
    kind: OverlayType,
    key: &'static str,
    label: &'static str,
    icon: &'static str,
    title: &'static str,
) -> OverlayDef {
    OverlayDef {
        kind,
        key,
        label,
        icon,
        title,
        has_settings: true,
    }
}

/// The hand-arranged overlay categories; Metrics and PvP are built from `MetricType`
#[rustfmt::skip]
pub(super) const OVERLAY_CATEGORIES: [(&str, &[OverlayDef]); 3] = [
    ("General", &[
        overlay(OverlayType::Personal, "personal", "Personal Stats", "fa-solid fa-chart-bar", "Your own stats for the current fight"),
        overlay(OverlayType::Raid, "raid", "Raid Frames", "fa-solid fa-users", "Group health, HoTs, shields and debuffs"),
        overlay(OverlayType::Alerts, "alerts", "Alerts", "fa-solid fa-bell", "Alert text from timers and effects"),
        overlay(OverlayType::CombatTime, "combat_time", "Combat Time", "fa-solid fa-stopwatch", "Time in the current fight"),
        overlay(OverlayType::OperationTimer, "operation_timer", "Op Timer", "fa-solid fa-hourglass-half", "Clock for the whole operation run"),
        overlay(OverlayType::AbilityCast, "ability_cast", "Abilities Cast", "fa-solid fa-list-ol", "Your recent casts"),
    ]),
    ("Encounter", &[
        overlay(OverlayType::BossHealth, "boss_health", "Boss Health", "fa-solid fa-heart-pulse", "Boss health bars with casts"),
        overlay(OverlayType::Challenges, "challenges", "Challenges", "fa-solid fa-trophy", "Challenge cards for the current boss"),
        overlay(OverlayType::TimersA, "timers_a", "Timers A", "fa-solid fa-clock", "Boss timers, group A"),
        overlay(OverlayType::TimersB, "timers_b", "Timers B", "fa-solid fa-clock", "Boss timers, group B"),
        overlay(OverlayType::Notes, "notes", "Notes", "fa-solid fa-note-sticky", "Boss notes written in the Encounter Builder"),
        overlay(OverlayType::BossPriority, "boss_priority", "Boss Priority", "fa-solid fa-forward", "The boss's next major cast and its ability cooldowns"),
    ]),
    ("Effects", &[
        overlay(OverlayType::EffectsA, "effects_a", "Effects A", "fa-solid fa-bolt", "Tracked effects, group A"),
        overlay(OverlayType::EffectsB, "effects_b", "Effects B", "fa-solid fa-bolt", "Tracked effects, group B"),
        overlay(OverlayType::EffectsC, "effects_c", "Effects C", "fa-solid fa-bolt", "Tracked effects, group C"),
        overlay(OverlayType::Cooldowns, "cooldowns", "Cooldowns A", "fa-solid fa-rotate", "Ability cooldowns, group A"),
        overlay(OverlayType::CooldownsB, "cooldowns_b", "Cooldowns B", "fa-solid fa-rotate", "Ability cooldowns, group B"),
        overlay(OverlayType::DotTracker, "dot_tracker", "DOT Tracker", "fa-solid fa-fire", "Your DoTs on each target"),
    ]),
];
