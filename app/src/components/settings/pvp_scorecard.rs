//! PvP scorecard overlay settings tab.

use dioxus::prelude::*;

use super::draft::SettingsDraft;
use super::frame_style::{FrameRow, StyleRow};
use super::page::Page;
use super::widgets::{Check, ColorRow, DynamicBackground, Override};

#[component]
pub fn PvpScorecardTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    let s = draft.current();
    let cfg = s.pvp_scorecard.clone();

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            show: rsx! {
                Check { label: "Show Title", checked: cfg.show_title, on_change: move |v| draft.edit(|s| s.pvp_scorecard.show_title = v) }
            },
            look: rsx! {
                DynamicBackground { checked: cfg.dynamic_background, on_change: move |v| draft.edit(|s| s.pvp_scorecard.dynamic_background = v) }
                StyleRow { draft, tab_key: tab, row: FrameRow::TextColor, label: "Value Font Color" }
                Override {
                    custom: cfg.label_color.is_some(),
                    on_reset: move |_| draft.edit(|s| s.pvp_scorecard.label_color = None),
                    ColorRow {
                        label: "Label Font Color",
                        value: cfg.label_color.unwrap_or(s.frame_style_for("pvp_scorecard").text_color),
                        on_change: move |v| draft.edit(|s| s.pvp_scorecard.label_color = Some(v)),
                    }
                }
            },
        }
    }
}
