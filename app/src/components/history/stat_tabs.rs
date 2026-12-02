//! Tabs under the Boss Statistics charts

use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StatTab {
    Disciplines,
    Challenges,
    Pulls,
}

#[component]
pub(super) fn StatTabBar(tab: Signal<StatTab>) -> Element {
    let tabs = [
        (StatTab::Disciplines, "Disciplines"),
        (StatTab::Challenges, "Challenges"),
        (StatTab::Pulls, "Pulls"),
    ];
    rsx! {
        div { class: "stat-tabs",
            div { class: "data-tab-selector",
                for (t, label) in tabs {
                    button {
                        key: "{label}",
                        class: if tab() == t { "data-tab active" } else { "data-tab" },
                        onclick: move |_| tab.set(t),
                        "{label}"
                    }
                }
            }
        }
    }
}
