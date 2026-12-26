use dioxus::prelude::*;

#[component]
pub fn ToggleSwitch(
    label: String,
    checked: bool,
    #[props(default)] title: String,
    #[props(default = "")] class: &'static str,
    /// Keep the click from reaching a clickable parent (a switch inside a button)
    #[props(default = false)]
    stop_propagation: bool,
    #[props(default = false)] disabled: bool,
    on_change: EventHandler<bool>,
) -> Element {
    rsx! {
        label {
            class: "toggle-switch-label {class}",
            title,
            onclick: move |e| {
                if stop_propagation {
                    e.stop_propagation();
                }
            },
            span { class: "toggle-switch",
                input {
                    r#type: "checkbox",
                    checked,
                    disabled,
                    onchange: move |e| on_change.call(e.checked()),
                }
                span { class: "toggle-slider" }
            }
            span { class: "toggle-text", "{label}" }
        }
    }
}
