use dioxus::prelude::*;

use super::draft::SettingsDraft;
use super::page::Page;
use super::widgets::Check;

#[component]
pub fn EnemyFramesTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    let s = draft.current();

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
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
