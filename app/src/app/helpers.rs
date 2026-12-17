//! Free helper functions used by the App shell.

use dioxus::prelude::*;
use std::collections::HashSet;

use crate::api;
use crate::components::{ToastSeverity, use_toast};
use crate::types::{AppConfig, MetricType, OverlayStatus, OverlayType};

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

/// What the bar measures and, for split bars, what each shade is
/// (`extract_values` in the backend's `overlay/metrics.rs`)
pub(super) fn metric_tooltip(metric: MetricType) -> &'static str {
    match metric {
        MetricType::Dps => "All damage dealt",
        MetricType::EDps => "All damage dealt. Solid: damage to bosses. Lighter: damage to everything else",
        MetricType::BossDps => "Damage dealt to bosses only",
        MetricType::Hps => "All healing done. Solid: effective healing. Lighter: overheal",
        MetricType::EHps => "Effective healing done. Solid: healing. Blue: shielding",
        MetricType::Tps => "Threat generated",
        MetricType::Dtps => "Damage taken after mitigation",
        MetricType::Htps => "All healing received. Solid: effective healing. Lighter: overheal",
        MetricType::Apm => "Actions per minute",
        MetricType::Interrupts => "Interrupt casts",
        MetricType::IncomingDamage => "Who is hitting you over the past 20 seconds",
    }
}

/// Font Awesome icon class for overlay button display
pub(super) fn metric_icon(metric: MetricType) -> &'static str {
    match metric {
        MetricType::Dps => "fa-solid fa-khanda",
        MetricType::EDps => "fa-solid fa-crosshairs",
        MetricType::BossDps => "fa-solid fa-skull",
        MetricType::Hps => "fa-solid fa-heart",
        MetricType::EHps => "fa-solid fa-hand-holding-heart",
        MetricType::Htps => "fa-solid fa-kit-medical",
        MetricType::Dtps => "fa-solid fa-shield",
        MetricType::Tps => "fa-solid fa-triangle-exclamation",
        MetricType::Apm => "fa-solid fa-gauge-high",
        MetricType::Interrupts => "fa-solid fa-hand",
        MetricType::IncomingDamage => "fa-solid fa-burst",
    }
}

/// One toggle on the Overlays page
pub(super) struct OverlayDef {
    pub kind: OverlayType,
    pub icon: &'static str,
    pub title: &'static str,
}

const fn overlay(kind: OverlayType, icon: &'static str, title: &'static str) -> OverlayDef {
    OverlayDef { kind, icon, title }
}

/// The hand-arranged overlay categories; Metrics and PvP are built from `MetricType`
#[rustfmt::skip]
pub(super) const OVERLAY_CATEGORIES: [(&str, &[OverlayDef]); 3] = [
    ("General", &[
        overlay(OverlayType::Personal, "fa-solid fa-chart-bar", "Your own stats for the current fight"),
        overlay(OverlayType::Raid, "fa-solid fa-users", "Group health, HoTs, shields and debuffs"),
        overlay(OverlayType::Alerts, "fa-solid fa-bell", "Alert text from timers and effects"),
        overlay(OverlayType::CombatTime, "fa-solid fa-stopwatch", "Time in the current fight"),
        overlay(OverlayType::OperationTimer, "fa-solid fa-hourglass-half", "Clock for the whole operation run"),
        overlay(OverlayType::AbilityCast, "fa-solid fa-list-ol", "Your recent casts"),
    ]),
    ("Encounter", &[
        overlay(OverlayType::BossHealth, "fa-solid fa-heart-pulse", "Boss health bars with casts"),
        overlay(OverlayType::Challenges, "fa-solid fa-trophy", "Challenge cards for the current boss"),
        overlay(OverlayType::TimersA, "fa-solid fa-clock", "Boss timers, group A"),
        overlay(OverlayType::TimersB, "fa-solid fa-clock", "Boss timers, group B"),
        overlay(OverlayType::Notes, "fa-solid fa-note-sticky", "Boss notes written in the Encounter Builder"),
        overlay(OverlayType::BossPriority, "fa-solid fa-forward", "The boss's next major cast and its ability cooldowns"),
    ]),
    ("Effects", &[
        overlay(OverlayType::EffectsA, "fa-solid fa-bolt", "Tracked effects, group A"),
        overlay(OverlayType::EffectsB, "fa-solid fa-bolt", "Tracked effects, group B"),
        overlay(OverlayType::EffectsC, "fa-solid fa-bolt", "Tracked effects, group C"),
        overlay(OverlayType::Cooldowns, "fa-solid fa-rotate", "Ability cooldowns, group A"),
        overlay(OverlayType::CooldownsB, "fa-solid fa-rotate", "Ability cooldowns, group B"),
        overlay(OverlayType::DotTracker, "fa-solid fa-fire", "Your DoTs on each target"),
    ]),
];
