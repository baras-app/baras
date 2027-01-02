use dioxus::prelude::*;

use crate::components::Slider;
use crate::types::{ClassColorConfig, ClassIconMode, Color, OverlayAppearanceConfig};
use baras_types::{MAX_BAR_GAP, METRIC_STYLE_KEY, uses_metric_layer};

use super::draft::{SettingsDraft, appearance_for, edit_appearance};
use super::frame_style::{FrameRow, StyleRow, WINDOW_ROWS};
use super::widgets::{Check, ColorRow, Group, Override, OwnRow, Section, SelectRow};

const CLASS_COLORS: [(&str, fn(&mut ClassColorConfig) -> &mut Color); 8] = [
    ("Sorcerer / Sage", |c| &mut c.sorcerer_sage),
    ("Assassin / Shadow", |c| &mut c.assassin_shadow),
    ("Juggernaut / Guardian", |c| &mut c.juggernaut_guardian),
    ("Marauder / Sentinel", |c| &mut c.marauder_sentinel),
    ("Mercenary / Commando", |c| &mut c.mercenary_commando),
    ("Powertech / Vanguard", |c| &mut c.powertech_vanguard),
    ("Operative / Scoundrel", |c| &mut c.operative_scoundrel),
    ("Sniper / Gunslinger", |c| &mut c.sniper_gunslinger),
];

const ICON_MODES: [(&str, &str); 3] = [("none", "None"), ("class", "Class"), ("discipline", "Discipline")];

fn icon_mode_key(mode: ClassIconMode) -> String {
    match mode {
        ClassIconMode::None => "none",
        ClassIconMode::Class => "class",
        ClassIconMode::Discipline => "discipline",
    }
    .to_string()
}

fn icon_mode_from(key: &str) -> ClassIconMode {
    match key {
        "class" => ClassIconMode::Class,
        "discipline" => ClassIconMode::Discipline,
        _ => ClassIconMode::None,
    }
}

#[component]
pub fn MetricsGlobalSection(draft: SettingsDraft) -> Element {
    let s = draft.current();
    let mut class_colors = s.class_colors.clone();
    // The metric style layer edits like an overlay's own overrides
    let layer = use_signal(|| METRIC_STYLE_KEY.to_string());

    rsx! {
        div { class: "settings-section",
            h4 { "Metric Overlays" }
            p { class: "hint",
                "Shared by all metric overlays and Challenges, overrides global settings. Individual overlays override global and metrics settings."
            }
            Section { group: Group::Look,
                StyleRow { draft, tab_key: layer, row: FrameRow::FontScale }
                StyleRow { draft, tab_key: layer, row: FrameRow::Opacity }
                StyleRow { draft, tab_key: layer, row: FrameRow::ContentOpacity }
                StyleRow { draft, tab_key: layer, row: FrameRow::TextColor }
                StyleRow { draft, tab_key: layer, row: FrameRow::Gradient }
                StyleRow { draft, tab_key: layer, row: FrameRow::Shine }
                StyleRow { draft, tab_key: layer, row: FrameRow::BarRadius }
                StyleRow { draft, tab_key: layer, row: FrameRow::BarTrack }
                StyleRow { draft, tab_key: layer, row: FrameRow::BarOutline }
                StyleRow { draft, tab_key: layer, row: FrameRow::BarOutlineColor }
                details { class: "collapsible",
                    summary { class: "collapsible-summary", "Window" }
                    for row in WINDOW_ROWS {
                        StyleRow { draft, tab_key: layer, row }
                    }
                    StyleRow { draft, tab_key: layer, row: FrameRow::Font }
                }
            }
            Section { group: Group::Background,
                StyleRow { draft, tab_key: layer, row: FrameRow::DynamicBackground }
                details { class: "collapsible",
                    summary { class: "collapsible-summary", "Class Colors" }
                    p { class: "hint", "The same for every overlay; no per-overlay override." }
                    for (label, field) in CLASS_COLORS {
                        ColorRow {
                            label,
                            value: *field(&mut class_colors),
                            on_change: move |v| draft.edit(|s| *field(&mut s.class_colors) = v),
                        }
                    }
                }
            }
            Section { group: Group::Layout,
                OwnRow {
                    Slider { label: "Bar Spacing", value: s.metric_bar_gap as f64, min: 0.0, max: MAX_BAR_GAP as f64, suffix: "px", on_change: move |v: f64| draft.edit(|s| s.metric_bar_gap = v as f32) }
                }
                Check { label: "Stack from Bottom", checked: s.metric_stack_from_bottom, on_change: move |v| draft.edit(|s| s.metric_stack_from_bottom = v) }
            }
            Section { group: Group::Content,
                Check { label: "Show Empty Bars", checked: s.metric_show_empty_bars, on_change: move |v| draft.edit(|s| s.metric_show_empty_bars = v) }
                OwnRow {
                    SelectRow {
                        label: "Icon Type",
                        value: icon_mode_key(s.class_icon_mode),
                        options: ICON_MODES.to_vec(),
                        on_change: move |v: String| draft.edit(|s| s.class_icon_mode = icon_mode_from(&v)),
                    }
                }
            }
        }
    }
}

/// Each follows All Metrics until changed
#[derive(Clone, Copy, PartialEq)]
pub enum MetricRow {
    /// Overlays outside All Metrics have it too, as an option of their own
    Spacing,
    StackFromBottom,
    ShowEmptyBars,
    IconType,
}

impl MetricRow {
    pub fn is_set(self, a: &OverlayAppearanceConfig) -> bool {
        let o = &a.overrides;
        match self {
            Self::Spacing => a.bar_gap.is_some(),
            Self::StackFromBottom => o.stack_from_bottom.is_some(),
            Self::ShowEmptyBars => o.show_empty_bars.is_some(),
            Self::IconType => o.class_icon_mode.is_some(),
        }
    }
}

#[component]
pub fn MetricOverrideRow(draft: SettingsDraft, tab_key: Signal<String>, row: MetricRow) -> Element {
    let s = draft.current();
    let a = appearance_for(&s, &tab_key());
    let o = a.overrides;
    let m = s.metric_options_for(&o);
    let shared = s.metric_options_for(&Default::default());
    // Back at the shared value, a row not saved as an override follows it again
    let saved_own = move || draft.with_saved(|s| s.appearances.get(&*tab_key.peek()).is_some_and(|a| row.is_set(a)));
    let check = move |label, checked, shared: bool, set: fn(&mut OverlayAppearanceConfig, Option<bool>)| {
        rsx! {
            Check {
                label,
                checked,
                on_change: move |v| edit_appearance(draft, &tab_key(), |a| set(a, (v != shared || saved_own()).then_some(v))),
            }
        }
    };
    let px = move |label, value: f32, shared: f32, max: f32, set: fn(&mut OverlayAppearanceConfig, Option<f32>)| {
        rsx! {
            Slider {
                label,
                value: value as f64,
                min: 0.0,
                max: max as f64,
                suffix: "px",
                on_change: move |v: f64| {
                    let v = v as f32;
                    edit_appearance(draft, &tab_key(), |a| set(a, (v != shared || saved_own()).then_some(v)))
                },
            }
        }
    };
    let custom = row.is_set(&a);
    let (reset, control): (fn(&mut OverlayAppearanceConfig), Element) = match row {
        MetricRow::Spacing => (
            |a| a.bar_gap = None,
            px(
                "Bar Spacing",
                s.bar_gap_for(&tab_key()).unwrap_or_default(),
                s.shared_bar_gap_for(&tab_key()).unwrap_or_default(),
                MAX_BAR_GAP,
                |a, v| a.bar_gap = v,
            ),
        ),
        MetricRow::StackFromBottom => (
            |a| a.overrides.stack_from_bottom = None,
            check(
                "Stack from Bottom",
                m.stack_from_bottom,
                shared.stack_from_bottom,
                |a, v| a.overrides.stack_from_bottom = v,
            ),
        ),
        MetricRow::ShowEmptyBars => (
            |a| a.overrides.show_empty_bars = None,
            check("Show Empty Bars", m.show_empty_bars, shared.show_empty_bars, |a, v| {
                a.overrides.show_empty_bars = v
            }),
        ),
        MetricRow::IconType => (
            |a| a.overrides.class_icon_mode = None,
            rsx! {
                SelectRow {
                    label: "Icon Type",
                    value: icon_mode_key(m.class_icon_mode),
                    options: ICON_MODES.to_vec(),
                    on_change: move |v: String| {
                        let mode = icon_mode_from(&v);
                        edit_appearance(draft, &tab_key(), |a| {
                            a.overrides.class_icon_mode = (mode != shared.class_icon_mode || saved_own()).then_some(mode);
                        })
                    },
                }
            },
        ),
    };

    if !uses_metric_layer(&tab_key()) {
        return rsx! { OwnRow { {control} } };
    }
    rsx! {
        Override { custom, metric: true, on_reset: move |_| edit_appearance(draft, &tab_key(), reset), {control} }
    }
}
