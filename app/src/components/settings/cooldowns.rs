//! Cooldown tracker overlay settings tab, shared by groups A and B.

use dioxus::prelude::*;

use crate::components::Slider;
use crate::types::{CooldownTrackerConfig, OverlaySettings};

use super::draft::SettingsDraft;
use super::frame_style::{FrameOverrideRow, FrameRow};
use super::page::Page;
use super::widgets::{BorderRows, Check, DynamicBackground, NumberRow, OwnRow, SelectRow};

/// Which of the cooldown overlays this tab edits
#[derive(Clone, Copy, PartialEq)]
pub enum CooldownGroup {
    A,
    B,
}

impl CooldownGroup {
    fn config(self, s: &OverlaySettings) -> &CooldownTrackerConfig {
        match self {
            Self::A => &s.cooldown_tracker,
            Self::B => &s.cooldown_tracker_b,
        }
    }

    fn config_mut(self, s: &mut OverlaySettings) -> &mut CooldownTrackerConfig {
        match self {
            Self::A => &mut s.cooldown_tracker,
            Self::B => &mut s.cooldown_tracker_b,
        }
    }
}

#[component]
pub fn CooldownsTab(
    draft: SettingsDraft,
    group: CooldownGroup,
    tab: Signal<String>,
    on_open_global: EventHandler<()>,
) -> Element {
    let current_settings = draft.current();
    let cfg = group.config(&current_settings).clone();
    let set = move |f: fn(&mut CooldownTrackerConfig, bool)| move |v: bool| draft.edit(|s| f(group.config_mut(s), v));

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
                        min: 16.0,
                        max: 128.0,
                        suffix: "px",
                        on_change: move |v: f64| draft.edit(|s| group.config_mut(s).icon_size = (v as u8).clamp(16, 128)),
                    }
                }
                OwnRow {
                    NumberRow {
                        label: "Max Displayed",
                        value: cfg.max_display as f64,
                        min: 1.0,
                        max: 20.0,
                        on_change: move |v: f64| draft.edit(|s| group.config_mut(s).max_display = (v as u8).clamp(1, 20)),
                    }
                }
                OwnRow {
                    SelectRow {
                        label: "Layout",
                        value: if cfg.layout_bar { "bars" } else { "icons" },
                        options: vec![("icons", "Icons"), ("bars", "Bars")],
                        on_change: move |v: String| draft.edit(|s| group.config_mut(s).layout_bar = v == "bars"),
                    }
                }
                Check { label: "Stack from Bottom", checked: cfg.stack_from_bottom, on_change: set(|c, v| c.stack_from_bottom = v) }
            },
            show: rsx! {
                Check { label: "Show Header", checked: cfg.show_header, on_change: set(|c, v| c.show_header = v) }
                Check { label: "Show Ability Names", checked: cfg.show_ability_names, on_change: set(|c, v| c.show_ability_names = v) }
                Check { label: "Sort by Remaining Time", checked: cfg.sort_by_remaining, on_change: set(|c, v| c.sort_by_remaining = v) }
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
                        on_color: move |v| draft.edit(|s| group.config_mut(s).border_color = v),
                    }
                }
            },
        }
    }
}
