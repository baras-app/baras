//! Notes overlay settings tab.

use dioxus::prelude::*;

use crate::components::Slider;

use super::draft::SettingsDraft;
use super::page::Page;
use super::widgets::{DynamicBackground, OwnRow};

#[component]
pub fn NotesTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    let s = draft.current();
    let cfg = s.notes_overlay.clone();

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            top: rsx! {
                OwnRow {
                    Slider {
                        label: "Font Size",
                        value: cfg.font_size as f64,
                        min: 6.0,
                        max: 24.0,
                        suffix: "px",
                        on_change: move |v: f64| draft.edit(|s| s.notes_overlay.font_size = (v as u8).clamp(6, 24)),
                    }
                }
            },
            look: rsx! {
                DynamicBackground { checked: cfg.dynamic_background, on_change: move |v| draft.edit(|s| s.notes_overlay.dynamic_background = v) }
            },
        }
    }
}
