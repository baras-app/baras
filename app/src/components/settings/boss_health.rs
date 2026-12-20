//! Boss health overlay settings tab.

use dioxus::prelude::*;

use crate::components::Slider;
use crate::types::{BossHealthConfig, IconPosition};

use super::draft::SettingsDraft;
use super::frame_style::{FrameOverrideRow, FrameRow};
use super::page::Page;
use super::widgets::{BorderRows, Check, ColorRow, DynamicBackground, OwnRow, SelectRow};

#[component]
pub fn BossHealthTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    let s = draft.current();
    let cfg = s.boss_health.clone();
    let set = move |f: fn(&mut BossHealthConfig, bool)| move |v: bool| draft.edit(|s| f(&mut s.boss_health, v));

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            top: rsx! {
                OwnRow {
                    Slider {
                        label: "Bosses Sized to Fit",
                        tooltip: "Bars are sized to fit this many. More than this and they shrink.",
                        value: cfg.visible_bosses as f64,
                        min: 1.0,
                        max: 7.0,
                        step: 1.0,
                        on_change: move |v: f64| draft.edit(|s| s.boss_health.visible_bosses = (v as u32).clamp(1, 7)),
                    }
                }
                OwnRow {
                    Slider {
                        label: "Lower Bar Scale",
                        value: (cfg.lower_bar_scale * 100.0) as i32 as f64,
                        min: 50.0,
                        max: 200.0,
                        step: 10.0,
                        suffix: "%",
                        on_change: move |v: f64| draft.edit(|s| s.boss_health.lower_bar_scale = (v as f32 / 100.0).clamp(0.5, 2.0)),
                    }
                }
                OwnRow {
                    SelectRow {
                        label: "Effect Icons",
                        value: match (cfg.show_icons, cfg.icon_position) {
                            (false, _) => "none",
                            (_, IconPosition::Top) => "top",
                            (_, IconPosition::Left) => "left",
                            (_, IconPosition::Right) => "right",
                            (_, IconPosition::Bottom) => "bottom",
                        }.to_string(),
                        options: vec![
                            ("none", "None"),
                            ("top", "Top"),
                            ("bottom", "Bottom"),
                            ("left", "Left (4 Slots)"),
                            ("right", "Right (4 Slots)"),
                        ],
                        on_change: move |v: String| {
                            let pos = match v.as_str() {
                                "none" => None,
                                "top" => Some(IconPosition::Top),
                                "left" => Some(IconPosition::Left),
                                "right" => Some(IconPosition::Right),
                                _ => Some(IconPosition::Bottom),
                            };
                            draft.edit(|s| {
                                s.boss_health.show_icons = pos.is_some();
                                if let Some(pos) = pos {
                                    s.boss_health.icon_position = pos;
                                }
                            });
                        },
                    }
                }
                if cfg.show_icons {
                    OwnRow {
                        Slider {
                            label: "Icon Scale",
                            value: (cfg.icon_scale * 100.0) as i32 as f64,
                            min: 50.0,
                            max: 200.0,
                            step: 10.0,
                            suffix: "%",
                            on_change: move |v: f64| draft.edit(|s| s.boss_health.icon_scale = (v as f32 / 100.0).clamp(0.5, 2.0)),
                        }
                    }
                }
            },
            show: rsx! {
                Check { label: "Show Current Target", checked: cfg.show_target, on_change: set(|c, v| c.show_target = v) }
                Check { label: "Show HP Value", checked: cfg.show_hp_value, on_change: set(|c, v| c.show_hp_value = v) }
                Check { label: "Show HP Markers", checked: cfg.show_hp_markers, on_change: set(|c, v| c.show_hp_markers = v) }
                Check { label: "Show Shields", checked: cfg.show_shield, on_change: set(|c, v| c.show_shield = v) }
                Check { label: "Clear After Combat", checked: cfg.clear_after_combat, on_change: set(|c, v| c.clear_after_combat = v) }
            },
            look: rsx! {
                DynamicBackground { checked: cfg.dynamic_background, on_change: set(|c, v| c.dynamic_background = v) }
                OwnRow {
                    ColorRow { label: "Bar Color", value: cfg.bar_color, on_change: move |v| draft.edit(|s| s.boss_health.bar_color = v) }
                }
                FrameOverrideRow { draft, tab_key: tab, row: FrameRow::Gradient }
                BorderRows {
                    show: cfg.show_border,
                    color: cfg.border_color,
                    on_show: set(|c, v| c.show_border = v),
                    on_color: move |v| draft.edit(|s| s.boss_health.border_color = v),
                }
            },
        }
    }
}
