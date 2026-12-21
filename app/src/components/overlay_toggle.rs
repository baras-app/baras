use dioxus::prelude::*;

use super::toggle_switch::ToggleSwitch;

/// A row picks its overlay for the settings panel; the switch turns it on or off
#[derive(Props, Clone, PartialEq)]
pub struct OverlayToggleProps {
    pub label: &'static str,
    pub icon: &'static str,
    #[props(default)]
    pub title: &'static str,
    pub active: bool,
    pub tab_key: &'static str,
    pub on_toggle: EventHandler<()>,
    pub on_settings: EventHandler<&'static str>,
    /// Tab key of the overlay the settings panel is showing
    #[props(default)]
    pub drawer_overlay: String,
}

#[component]
pub fn OverlayToggle(props: OverlayToggleProps) -> Element {
    let OverlayToggleProps {
        label,
        icon,
        title,
        active,
        tab_key,
        on_toggle,
        on_settings,
        drawer_overlay,
    } = props;
    let editing = tab_key == drawer_overlay;
    rsx! {
        div { class: if editing { "overlay-toggle editing" } else { "overlay-toggle" },
            "data-tip": "overlay-{tab_key}",
            button {
                class: if active { "btn btn-overlay btn-active" } else { "btn btn-overlay" },
                title: if title.is_empty() { label } else { title },
                onclick: move |_| on_settings.call(tab_key),
                i { class: "{icon} overlay-btn-icon" }
                span { class: "overlay-btn-label", "{label}" }
            }
            ToggleSwitch {
                label: String::new(),
                checked: active,
                title: if active { format!("Turn off {label}") } else { format!("Turn on {label}") },
                class: "overlay-toggle-switch",
                on_change: move |_| on_toggle.call(()),
            }
        }
    }
}
