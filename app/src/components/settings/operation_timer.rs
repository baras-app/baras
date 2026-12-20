//! Operation timer overlay settings tab.

use dioxus::prelude::*;

use super::draft::SettingsDraft;
use super::page::Page;
use super::widgets::{Check, DynamicBackground};

#[component]
pub fn OperationTimerTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    let s = draft.current();
    let cfg = s.operation_timer.clone();

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            show: rsx! {
                Check { label: "Show Title", checked: cfg.show_title, on_change: move |v| draft.edit(|s| s.operation_timer.show_title = v) }
            },
            look: rsx! {
                DynamicBackground { checked: cfg.dynamic_background, on_change: move |v| draft.edit(|s| s.operation_timer.dynamic_background = v) }
            },
        }
    }
}
