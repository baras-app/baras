use baras_types::{ContentBuilds, InstanceKind};
use dioxus::prelude::*;

use super::effect_kit::KitField;
use super::modal::ConfirmDialog;

fn label(content: Option<InstanceKind>) -> &'static str {
    content.map_or("Default", InstanceKind::label)
}

/// Which build the header shows. `shown`: None = the default one.
/// `in_use`: the build effects run with now, None = not known
#[component]
pub(crate) fn KitContent(
    builds: ContentBuilds,
    shown: Option<InstanceKind>,
    in_use: Option<Option<InstanceKind>>,
    on_show: EventHandler<Option<InstanceKind>>,
    on_drop: EventHandler<InstanceKind>,
) -> Element {
    let mut dropping = use_signal(|| None::<InstanceKind>);
    let has_own = |content: Option<InstanceKind>| content.is_some_and(|c| builds.has_own(c));
    rsx! {
        KitField { label: "Build",
            div { class: "filter-pills",
                for content in std::iter::once(None).chain(InstanceKind::ALL.map(Some)) {
                    button {
                        class: if content == shown { "seg active" } else { "seg" },
                        title: if has_own(content) { "Has its own build" } else if content.is_some() { "Uses the default build" },
                        "aria-pressed": "{content == shown}",
                        onclick: move |_| on_show.call(content),
                        "{label(content)}"
                        if has_own(content) {
                            span { class: "kit-mark" }
                        }
                        if in_use == Some(content) {
                            span { class: "tag tag-success", "Active" }
                        }
                    }
                }
            }
            if let Some(content) = shown {
                if builds.has_own(content) {
                    button { class: "btn btn-sm", onclick: move |_| dropping.set(Some(content)), "Use Default Build" }
                } else {
                    span { class: "hint", "Uses the default build until you change it here" }
                }
            }
        }
        if let Some(content) = dropping() {
            ConfirmDialog {
                question: "Use Default Build for {content.label()}?",
                consequence: "Removes the talents and gear you picked for {content.label()}. This cannot be undone.",
                confirm_label: "Use Default Build",
                on_confirm: move |_| {
                    dropping.set(None);
                    on_drop.call(content);
                },
                on_cancel: move |_| dropping.set(None),
            }
        }
    }
}
