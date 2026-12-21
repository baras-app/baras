use dioxus::prelude::*;

use crate::api;

/// System font picker; `default_label` adds a first option with an empty value
#[component]
pub fn FontSelect(
    value: String,
    on_change: EventHandler<String>,
    #[props(default)] default_label: Option<&'static str>,
    #[props(default)] class: Option<&'static str>,
) -> Element {
    let mut fonts = use_signal(Vec::<String>::new);
    use_future(move || async move {
        fonts.set(api::list_system_fonts().await);
    });
    rsx! {
        select {
            class,
            onchange: move |e| on_change.call(e.value()),
            if let Some(label) = default_label {
                option { value: "", selected: value.is_empty(), "{label}" }
            }
            // `selected` per option: the list arrives after the first render
            for font in fonts.read().iter() {
                option { key: "{font}", value: "{font}", selected: *font == value, "{font}" }
            }
        }
    }
}
