//! Enemy frames (PvP) overlay settings tab.

use dioxus::prelude::*;

use crate::components::Slider;

use super::draft::SettingsDraft;
use super::page::Page;
use super::widgets::{Check, OwnRow};

#[component]
pub fn EnemyFramesTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    let s = draft.current();

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            top: rsx! {
                OwnRow {
                    Slider {
                        label: "Frame Scale",
                        value: s.enemy_frames.scale as f64,
                        min: 0.5,
                        max: 2.0,
                        step: 0.05,
                        on_change: move |v: f64| draft.edit(|s| s.enemy_frames.scale = (v as f32).clamp(0.5, 2.0)),
                    }
                }
            },
            show: rsx! {
                Check { label: "Show Current Target", checked: s.enemy_frames.show_target, on_change: move |v| draft.edit(|s| s.enemy_frames.show_target = v) }
            },
            look: rsx! {
                p { class: "hint",
                    i { class: "fa-solid fa-info-circle" }
                    " HP bars use the class colors under Global › Metric Overlays."
                }
            },
        }
    }
}
