use dioxus::prelude::*;

use super::draft::SettingsDraft;
use super::frame_style::{FrameRow, StyleRow};
use super::page::Page;
use super::widgets::Check;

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
                StyleRow { draft, tab_key: tab, row: FrameRow::DynamicBackground }
            },
        }
    }
}
