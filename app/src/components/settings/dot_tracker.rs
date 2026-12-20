//! DOT tracker overlay settings tab.

use dioxus::prelude::*;

use crate::components::Slider;
use crate::types::DotTrackerConfig;

use super::draft::SettingsDraft;
use super::frame_style::{FrameOverrideRow, FrameRow};
use super::page::Page;
use super::widgets::{BorderRows, Check, DynamicBackground, NumberRow, OwnRow, SelectRow};

#[component]
pub fn DotTrackerTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    let s = draft.current();
    let cfg = s.dot_tracker.clone();
    let set = move |f: fn(&mut DotTrackerConfig, bool)| move |v: bool| draft.edit(|s| f(&mut s.dot_tracker, v));

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            top: rsx! {
                OwnRow {
                    Slider {
                        label: "Icon/Bar Size",
                        value: cfg.icon_size as f64,
                        min: 12.0,
                        max: 48.0,
                        suffix: "px",
                        on_change: move |v: f64| draft.edit(|s| s.dot_tracker.icon_size = (v as u8).clamp(12, 48)),
                    }
                }
                OwnRow {
                    NumberRow {
                        label: "Max Targets",
                        value: cfg.max_targets as f64,
                        min: 1.0,
                        max: 10.0,
                        on_change: move |v: f64| draft.edit(|s| s.dot_tracker.max_targets = (v as u8).clamp(1, 10)),
                    }
                }
                OwnRow {
                    SelectRow {
                        label: "Layout",
                        value: if cfg.layout_bar { "bars" } else { "icons" },
                        options: vec![("icons", "Icons"), ("bars", "Bars")],
                        on_change: move |v: String| draft.edit(|s| s.dot_tracker.layout_bar = v == "bars"),
                    }
                }
                Check { label: "Stack from Bottom", checked: cfg.stack_from_bottom, on_change: set(|c, v| c.stack_from_bottom = v) }
                if !cfg.layout_bar {
                    Check { label: "Right-Align Icons", checked: cfg.right_align_icons, on_change: set(|c, v| c.right_align_icons = v) }
                }
            },
            show: rsx! {
                Check { label: "Show Header", checked: cfg.show_header, on_change: set(|c, v| c.show_header = v) }
                if cfg.layout_bar {
                    Check { label: "Show Effect Names", checked: cfg.show_effect_names, on_change: set(|c, v| c.show_effect_names = v) }
                }
                Check { label: "Show Countdown", checked: cfg.show_countdown, on_change: set(|c, v| c.show_countdown = v) }
            },
            look: rsx! {
                DynamicBackground { checked: cfg.dynamic_background, on_change: set(|c, v| c.dynamic_background = v) }
                // Bars only: icons have no gradient or outline
                if cfg.layout_bar {
                    FrameOverrideRow { draft, tab_key: tab, row: FrameRow::Gradient }
                    BorderRows {
                        show: cfg.show_border,
                        color: cfg.border_color,
                        on_show: set(|c, v| c.show_border = v),
                        on_color: move |v| draft.edit(|s| s.dot_tracker.border_color = v),
                    }
                }
            },
        }
    }
}
