use dioxus::prelude::*;

use crate::components::toggle_switch::ToggleSwitch;

/// Its id is the jump list's scroll target
#[component]
pub(super) fn SettingsGroup(
    id: &'static str,
    title: &'static str,
    #[props(default)] desc: String,
    #[props(default)] note: String,
    children: Element,
) -> Element {
    rsx! {
        div { class: "settings-section app-settings-card", id,
            h4 { "{title}" }
            if !desc.is_empty() {
                p { class: "hint", "{desc}" }
            }
            {children}
            if !note.is_empty() {
                p { class: "hint", "{note}" }
            }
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
