//! Combat time overlay settings tab.

use dioxus::prelude::*;

use super::draft::SettingsDraft;
use super::page::Page;
use super::widgets::{Check, DynamicBackground};

#[component]
pub fn CombatTimeTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    let s = draft.current();
    let cfg = s.combat_time.clone();

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            show: rsx! {
                Check { label: "Show Title", checked: cfg.show_title, on_change: move |v| draft.edit(|s| s.combat_time.show_title = v) }
                Check { label: "Clear After Combat", checked: cfg.clear_after_combat, on_change: move |v| draft.edit(|s| s.combat_time.clear_after_combat = v) }
            },
            look: rsx! {
                DynamicBackground { checked: cfg.dynamic_background, on_change: move |v| draft.edit(|s| s.combat_time.dynamic_background = v) }
            },
        }
    }
}
