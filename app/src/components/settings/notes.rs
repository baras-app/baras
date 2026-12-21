use dioxus::prelude::*;

use super::draft::SettingsDraft;
use super::page::Page;
use super::widgets::DynamicBackground;

#[component]
pub fn NotesTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    let s = draft.current();
    let cfg = s.notes_overlay.clone();

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            look: rsx! {
                DynamicBackground { checked: cfg.dynamic_background, on_change: move |v| draft.edit(|s| s.notes_overlay.dynamic_background = v) }
            },
        }
    }
}
