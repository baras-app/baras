use dioxus::prelude::*;

use crate::state::{Config, use_config};

use super::rows::{SettingRow, SettingsGroup};
use crate::api;
use crate::components::HotkeyInput;
use crate::shortcuts::key_text;
use baras_types::HotkeySettings;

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

/// A function, not a component: props can't compare the `field` fn pointer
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
                    Config::save("hotkey", move |cfg| *field(&mut cfg.hotkeys) = v);
                },
            }
        }
    }
}

#[component]
pub(super) fn HotkeysSection() -> Element {
    let config = use_config().value;
    let ocr_enabled = config.read().ocr_enabled && !super::super::helpers::is_macos();
    let hotkeys = use_signal(|| config.read().hotkeys.clone());
    let wayland = use_resource(api::is_wayland_session);

    rsx! {
        SettingsGroup {
            id: "set-keys",
            title: "Global Hotkeys",
            desc: "Takes effect after a restart.",
            if wayland().unwrap_or(false) {
                p { class: "hint hint-warning",
                    i { class: "fa-solid fa-triangle-exclamation" }
                    " On Wayland, global hotkeys need a desktop that supports the global shortcuts portal. Check your desktop's documentation."
                }
            }
            {hotkey_row("Show / Hide Overlays", hotkeys, |h| &mut h.toggle_visibility)}
            {hotkey_row("Lock / Unlock Overlays", hotkeys, |h| &mut h.toggle_move_mode)}
            {hotkey_row("Raid Frame Interaction", hotkeys, |h| &mut h.toggle_rearrange_mode)}
            {hotkey_row("Start / Stop Operation Timer", hotkeys, |h| &mut h.toggle_operation_timer)}
            if ocr_enabled {
                {hotkey_row("Read Raid Frame Names", hotkeys, |h| &mut h.detect_raid_names)}
            }
            {hotkey_row("Resume Live Log", hotkeys, |h| &mut h.toggle_live_mode)}
        }
        SettingsGroup {
            id: "set-shortcuts",
            title: "In-App Shortcuts",
            desc: "Only work while the window is focused.",
            ul { class: "app-settings-keys",
                for (key, action) in IN_APP_SHORTCUTS {
                    li { key: "{key}", kbd { {key_text(key)} } span { "{action}" } }
                }
            }
            p { class: "hint", {key_text("Ignored while typing in a field, except Ctrl+S.")} }
        }
    }
}
