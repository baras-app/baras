use dioxus::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum BulkAction {
    Enabled(bool),
    Audio(bool),
    Export,
    /// From every tab
    ExportOwn,
}

const ACTIONS: [(BulkAction, &str, &str); 5] = [
    (BulkAction::Enabled(true), "fa-power-off", "Enable"),
    (BulkAction::Enabled(false), "fa-ban", "Disable"),
    (BulkAction::Audio(true), "fa-volume-high", "Audio On"),
    (BulkAction::Audio(false), "fa-volume-xmark", "Audio Off"),
    (BulkAction::Export, "fa-file-export", "Export"),
];

#[component]
pub(crate) fn BulkMenu(count: usize, total: usize, on_pick: EventHandler<BulkAction>) -> Element {
    let mut open = use_signal(|| false);
    let filtered = count < total;
    let scope = if filtered {
        format!("the {count} effects shown")
    } else {
        format!("all {count} effects in this list")
    };
    rsx! {
        div { class: "nav-menu",
            button {
                class: if filtered { "btn btn-sm bulk-trigger filtered" } else { "btn btn-sm bulk-trigger" },
                title: "Bulk actions on {scope}",
                onclick: move |_| open.toggle(),
                if filtered { "{count} of {total} shown " } else { "All {total} shown " }
                i { class: "fa-solid fa-caret-down" }
            }
            if open() {
                div { class: "nav-menu-backdrop", onclick: move |_| open.set(false) }
                div { class: "nav-menu-list align-right", onclick: move |_| open.set(false),
                    div { class: "multi-select-group", "For {scope}" }
                    for (action, icon, label) in ACTIONS {
                        button { class: "nav-menu-item", disabled: count == 0, onclick: move |_| on_pick.call(action),
                            i { class: "fa-solid {icon}" }
                            "{label}"
                        }
                    }
                    div { class: "nav-menu-divider" }
                    button {
                        class: "nav-menu-item",
                        title: "Your custom and modified effects from every list",
                        onclick: move |_| on_pick.call(BulkAction::ExportOwn),
                        i { class: "fa-solid fa-file-export" }
                        "Export All Custom and Modified"
                    }
                }
            }
        }
    }
}
