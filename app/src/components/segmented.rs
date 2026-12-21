use dioxus::prelude::*;

/// Pick one of a few values: `filter-pills` > `seg` buttons, the picked one `active`
#[component]
pub fn Segmented<T: Copy + PartialEq + 'static>(
    value: T,
    options: Vec<(T, &'static str)>,
    on_change: EventHandler<T>,
    #[props(default)] title: &'static str,
    #[props(default)] class: &'static str,
) -> Element {
    rsx! {
        div { class: "filter-pills {class}", title: (!title.is_empty()).then_some(title),
            for (v, label) in options {
                button {
                    class: if v == value { "seg active" } else { "seg" },
                    onclick: move |_| on_change.call(v),
                    "{label}"
                }
            }
        }
    }
}
