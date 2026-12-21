use dioxus::prelude::*;

use super::draft::SettingsDraft;
use super::frame_style::{FrameRow, StyleRow};
use super::page::Page;

#[component]
pub fn NotesTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            look: rsx! {
                StyleRow { draft, tab_key: tab, row: FrameRow::DynamicBackground }
            },
        }
    }
}
