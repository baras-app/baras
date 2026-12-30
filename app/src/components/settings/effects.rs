use baras_types::MAX_ICON_SPACING;
use dioxus::prelude::*;

use crate::components::slider::Slider;
use crate::types::{EffectsConfig, EffectsLayout, OverlaySettings};

use super::draft::SettingsDraft;
use super::frame_style::{FrameRow, StyleRow};
use super::metrics_global::{MetricOverrideRow, MetricRow};
use super::page::Page;
use super::widgets::{Check, OwnRow, SelectRow};

#[derive(Clone, Copy, PartialEq)]
pub enum EffectsGroup {
    A,
    B,
    C,
}

impl EffectsGroup {
    fn config(self, s: &OverlaySettings) -> &EffectsConfig {
        match self {
            Self::A => &s.effects_a,
            Self::B => &s.effects_b,
            Self::C => &s.effects_c,
        }
    }

    fn config_mut(self, s: &mut OverlaySettings) -> &mut EffectsConfig {
        match self {
            Self::A => &mut s.effects_a,
            Self::B => &mut s.effects_b,
            Self::C => &mut s.effects_c,
        }
    }
}

#[component]
pub fn EffectsTab(
    draft: SettingsDraft,
    group: EffectsGroup,
    tab: Signal<String>,
    on_open_global: EventHandler<()>,
) -> Element {
    let current_settings = draft.current();
    let cfg = group.config(&current_settings).clone();
    let set = move |f: fn(&mut EffectsConfig, bool)| move |v: bool| draft.edit(|s| f(group.config_mut(s), v));
    let spacing_tooltip = match cfg.layout {
        EffectsLayout::Horizontal => "More space shows more of the names under the icons",
        _ => "",
    };

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            top: rsx! {
                OwnRow {
                    SelectRow {
                        label: "Layout",
                        value: match cfg.layout {
                            EffectsLayout::Horizontal => "horizontal",
                            EffectsLayout::Vertical => "vertical",
                            EffectsLayout::Bar => "bars",
                        }.to_string(),
                        options: vec![("horizontal", "Horizontal"), ("vertical", "Vertical"), ("bars", "Bars")],
                        on_change: move |v: String| draft.edit(|s| {
                            group.config_mut(s).layout = match v.as_str() {
                                "vertical" => EffectsLayout::Vertical,
                                "bars" => EffectsLayout::Bar,
                                _ => EffectsLayout::Horizontal,
                            };
                        }),
                    }
                }
                if cfg.layout == EffectsLayout::Bar {
                    MetricOverrideRow { draft, tab_key: tab, row: MetricRow::Spacing }
                } else {
                    OwnRow {
                        Slider {
                            label: "Icon Spacing",
                            value: cfg.icon_spacing as f64,
                            min: 0.0,
                            max: MAX_ICON_SPACING as f64,
                            suffix: "px",
                            tooltip: spacing_tooltip,
                            on_change: move |v: f64| draft.edit(|s| group.config_mut(s).icon_spacing = v as f32),
                        }
                    }
                }
                Check { label: "Stack from Bottom", checked: cfg.stack_from_bottom, on_change: set(|c, v| c.stack_from_bottom = v) }
            },
            show: rsx! {
                Check { label: "Show Header", checked: cfg.show_header, on_change: set(|c, v| c.show_header = v) }
                Check { label: "Show Countdown", checked: cfg.show_countdown, on_change: set(|c, v| c.show_countdown = v) }
                Check { label: "Show Effect Names", checked: cfg.show_effect_names, on_change: set(|c, v| c.show_effect_names = v) }
                Check { label: "Emphasize Effect Charges", checked: cfg.stack_priority, on_change: set(|c, v| c.stack_priority = v) }
            },
            look: rsx! {
                StyleRow { draft, tab_key: tab, row: FrameRow::DynamicBackground }
                // Bars only: icons have no gradient or outline
                if cfg.layout == EffectsLayout::Bar {
                    StyleRow { draft, tab_key: tab, row: FrameRow::Gradient }
                }
            },
        }
    }
}
