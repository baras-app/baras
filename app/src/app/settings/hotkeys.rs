//! Settings → Hotkeys: the global hotkeys and a reference of in-app shortcuts.

use dioxus::prelude::*;

use super::super::helpers::save_setting;
use super::rows::{SettingRow, SettingsGroup};
use crate::api;
use crate::components::HotkeyInput;
use baras_types::HotkeySettings;

use crate::types::AppConfig;

const IN_APP_SHORTCUTS: [(&str, &str); 9] = [
    ("Esc", "Close the topmost dialog, drawer or fullscreen view"),
    ("L", "Toggle the log file browser"),
    ("[  ]", "Previous / next tab"),
    ("↑  ↓", "Previous / next encounter in Analysis"),
    ("1 – 0", "Pick an Analysis view"),
    ("Ctrl+S", "Save the open timer or effect form"),
    ("S", "Collapse / expand the sidebar"),
    ("F", "Toggle Analysis fullscreen"),
    ("X", "Clear all filters"),
];

/// One global hotkey; an empty value clears it. A function, not a component:
/// `field` is a function pointer, which props can't compare
fn hotkey_row(
    label: &'static str,
    mut hotkeys: Signal<HotkeySettings>,
    field: fn(&mut HotkeySettings) -> &mut Option<String>,
) -> Element {
    let value = field(&mut hotkeys.read().clone()).clone().unwrap_or_default();
    rsx! {
        SettingRow { label,
            HotkeyInput {
                value,
                on_change: move |v: String| {
                    let v = (!v.is_empty()).then_some(v);
                    *field(&mut hotkeys.write()) = v.clone();
                    save_setting("hotkey", move |cfg| *field(&mut cfg.hotkeys) = v);
                },
            }
        }
    }
}

#[component]
pub(super) fn HotkeysSection(config: Signal<AppConfig>, ocr_enabled: Signal<bool>) -> Element {
    let hotkeys = use_signal(|| config.read().hotkeys.clone());
    let wayland = use_resource(api::is_wayland_session);

    rsx! {
        SettingsGroup {
            id: "set-keys",
            title: "Hotkeys",
            desc: "Work while the game has focus. Click a field and press keys; Backspace clears. Takes effect after a restart.",
            if wayland().unwrap_or(false) {
                p { class: "hint hint-warning",
                    i { class: "fa-solid fa-triangle-exclamation" }
                    " On Wayland, hotkeys need a desktop that supports the global shortcuts portal. Refer to your desktop environment's documentation."
                }
            }
            {hotkey_row("Show / Hide Overlays", hotkeys, |h| &mut h.toggle_visibility)}
            {hotkey_row("Lock / Unlock Overlays", hotkeys, |h| &mut h.toggle_move_mode)}
            {hotkey_row("Raid Frame Interaction", hotkeys, |h| &mut h.toggle_rearrange_mode)}
            {hotkey_row("Start / Stop Operation Timer", hotkeys, |h| &mut h.toggle_operation_timer)}
            if ocr_enabled() {
                {hotkey_row("Read Raid Frame Names", hotkeys, |h| &mut h.detect_raid_names)}
            }
            {hotkey_row("Resume Live Log", hotkeys, |h| &mut h.toggle_live_mode)}
            details { class: "app-settings-shortcuts",
                summary { "In-App Shortcuts" }
                ul { class: "app-settings-keys",
                    for (key, action) in IN_APP_SHORTCUTS {
                        li { key: "{key}", kbd { "{key}" } span { "{action}" } }
                    }
                }
                p { class: "hint", "Ignored while typing in a field, except Ctrl+S." }
            }
        }
    }
}
