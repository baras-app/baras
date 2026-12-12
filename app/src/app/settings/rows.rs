//! Row markup shared by every section of the Settings tab: a captioned group
//! card of rows, label (and an optional one-line hint) left, control right.

use dioxus::prelude::*;

use crate::components::toggle_switch::ToggleSwitch;

/// A section: its caption (the jump list's scroll target) and a card of rows
#[component]
pub(super) fn SettingsGroup(
    id: &'static str,
    title: &'static str,
    /// Small print under the card
    #[props(default)]
    note: String,
    children: Element,
) -> Element {
    rsx! {
        h5 { class: "app-settings-caption", id, "{title}" }
        div { class: "app-settings-group", {children} }
        if !note.is_empty() {
            p { class: "app-settings-note", "{note}" }
        }
    }
}

#[component]
pub(super) fn SettingRow(
    label: String,
    #[props(default)] hint: String,
    /// Greyed out: the option it depends on is off
    #[props(default)]
    dim: bool,
    #[props(default)] children: Element,
) -> Element {
    rsx! {
        div { class: if dim { "app-settings-row dim" } else { "app-settings-row" },
            div { class: "app-settings-label",
                span { "{label}" }
                if !hint.is_empty() {
                    small { "{hint}" }
                }
            }
            div { class: "app-settings-control", {children} }
        }
    }
}

/// A row whose control is an on/off switch, after any extra controls in `children`
#[component]
pub(super) fn SwitchRow(
    label: String,
    #[props(default)] hint: String,
    checked: bool,
    on_change: EventHandler<bool>,
    #[props(default)] dim: bool,
    #[props(default)] children: Element,
) -> Element {
    rsx! {
        SettingRow { label, hint, dim,
            {children}
            ToggleSwitch { label: "", checked, on_change }
        }
    }
}
