//! DOT tracker overlay settings tab.

use dioxus::prelude::*;

use crate::components::Slider;
use crate::types::DotTrackerConfig;

use super::draft::SettingsDraft;
use super::frame_style::TextColorRow;
use super::widgets::{BorderRows, Check, DynamicBackground, FontScale, Group, NumberRow, ResetRow, Section, SelectRow};

#[component]
pub fn DotTrackerTab(draft: SettingsDraft, actions: Element) -> Element {
    let s = draft.current();
    let cfg = s.dot_tracker.clone();
    let set = move |f: fn(&mut DotTrackerConfig, bool)| move |v: bool| draft.edit(|s| f(&mut s.dot_tracker, v));

    rsx! {
        div { class: "settings-section",
            Section { group: Group::Background,
                DynamicBackground { checked: cfg.dynamic_background, on_change: set(|c, v| c.dynamic_background = v) }
                if cfg.layout_bar {
                    Check { label: "Gradient Bars", checked: cfg.bar_gradient, on_change: set(|c, v| c.bar_gradient = v) }
                    BorderRows {
                        show: cfg.show_border,
                        color: cfg.border_color,
                        on_show: set(|c, v| c.show_border = v),
                        on_color: move |v| draft.edit(|s| s.dot_tracker.border_color = v),
                    }
                }
            }
            Section { group: Group::Layout,
                Slider {
                    label: "Icon/Bar Size",
                    value: cfg.icon_size as f64,
                    min: 12.0,
                    max: 48.0,
                    suffix: "px",
                    on_change: move |v: f64| draft.edit(|s| s.dot_tracker.icon_size = (v as u8).clamp(12, 48)),
                }
                NumberRow {
                    label: "Max Targets",
                    value: cfg.max_targets as f64,
                    min: 1.0,
                    max: 10.0,
                    on_change: move |v: f64| draft.edit(|s| s.dot_tracker.max_targets = (v as u8).clamp(1, 10)),
                }
                SelectRow {
                    label: "Layout",
                    value: if cfg.layout_bar { "bars" } else { "icons" },
                    options: vec![("icons", "Icons"), ("bars", "Bars")],
                    on_change: move |v: String| draft.edit(|s| s.dot_tracker.layout_bar = v == "bars"),
                }
                Check { label: "Stack from Bottom", checked: cfg.stack_from_bottom, on_change: set(|c, v| c.stack_from_bottom = v) }
                if !cfg.layout_bar {
                    Check { label: "Right-Align Icons", checked: cfg.right_align_icons, on_change: set(|c, v| c.right_align_icons = v) }
                }
            }
            Section { group: Group::Content,
                Check { label: "Show Header", checked: cfg.show_header, on_change: set(|c, v| c.show_header = v) }
                if cfg.layout_bar {
                    Check { label: "Show Effect Names", checked: cfg.show_effect_names, on_change: set(|c, v| c.show_effect_names = v) }
                }
                Check { label: "Show Countdown", checked: cfg.show_countdown, on_change: set(|c, v| c.show_countdown = v) }
            }
            Section { group: Group::Text,
                FontScale { value: cfg.font_scale, on_change: move |v| draft.edit(|s| s.dot_tracker.font_scale = v) }
                TextColorRow { draft, overlay: "dot_tracker" }
            }
            ResetRow {
                on_reset: move |_| draft.edit(|s| {
                    s.dot_tracker = DotTrackerConfig::default();
                }),
                actions,
            }
        }
    }
}
