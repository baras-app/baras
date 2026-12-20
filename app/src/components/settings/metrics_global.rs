//! Options shared by every metric overlay (bar sizing, class colors): the
//! global values and one overlay's overrides of them.

use dioxus::prelude::*;

use crate::components::Slider;
use crate::types::{ClassColorConfig, ClassIconMode, Color, OverlayAppearanceConfig};
use baras_types::{MAX_BAR_GAP, MAX_BAR_RADIUS};

use super::draft::{SettingsDraft, appearance_for, edit_appearance};
use super::widgets::{Check, ColorRow, DynamicBackground, Group, Override, PercentSlider, Section, SelectRow};

/// The eight class colors: label and field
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

/// Global metric options, on the Global tab
#[component]
pub fn MetricsGlobalSection(draft: SettingsDraft) -> Element {
    let s = draft.current();
    let mut class_colors = s.class_colors.clone();

    rsx! {
        div { class: "settings-section",
            h4 { "Metric Overlays" }
            p { class: "hint", "Options shared by all metric overlays and Challenges." }
            Section { group: Group::Background,
                DynamicBackground { checked: s.metric_dynamic_background, on_change: move |v| draft.edit(|s| s.metric_dynamic_background = v) }
                Check { label: "Show Background Bar", checked: s.metric_show_background_bar, on_change: move |v| draft.edit(|s| s.metric_show_background_bar = v) }
                PercentSlider { label: "Gradient Intensity", value: s.metric_gradient_intensity, min: 0.0, max: 60.0, step: 2.0, on_change: move |v| draft.edit(|s| s.metric_gradient_intensity = v) }
                Slider {
                    label: "Content Opacity",
                    value: s.metric_content_opacity.unwrap_or(s.frame_style.content_opacity) as f64,
                    min: 0.0,
                    max: 255.0,
                    tooltip: "How solid the bars and icons are on metric overlays and Challenges. Text stays solid.",
                    on_change: move |v: f64| draft.edit(|s| s.metric_content_opacity = Some(v.round() as u8)),
                }
                Slider {
                    label: "Bar Corner Radius",
                    value: s.metric_bar_radius as f64,
                    min: 0.0,
                    max: MAX_BAR_RADIUS as f64,
                    suffix: "px",
                    on_change: move |v: f64| draft.edit(|s| s.metric_bar_radius = v as f32),
                }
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
                Slider { label: "Bar Spacing", value: s.metric_bar_gap as f64, min: 0.0, max: MAX_BAR_GAP as f64, suffix: "px", on_change: move |v: f64| draft.edit(|s| s.metric_bar_gap = v as f32) }
                Check { label: "Stack from Bottom", checked: s.metric_stack_from_bottom, on_change: move |v| draft.edit(|s| s.metric_stack_from_bottom = v) }
            }
            Section { group: Group::Content,
                Check { label: "Show Empty Bars", checked: s.metric_show_empty_bars, on_change: move |v| draft.edit(|s| s.metric_show_empty_bars = v) }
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

/// One shared metric option an overlay may override; each follows the Global tab until changed
#[derive(Clone, Copy, PartialEq)]
pub enum MetricRow {
    DynamicBackground,
    BackgroundBar,
    Gradient,
    Radius,
    Spacing,
    StackFromBottom,
    ShowEmptyBars,
    IconType,
}

#[component]
pub fn MetricOverrideRow(draft: SettingsDraft, tab_key: Signal<String>, row: MetricRow) -> Element {
    let s = draft.current();
    let a = appearance_for(&s, &tab_key());
    let o = a.overrides;
    let m = s.metric_options_for(&o);
    let check = move |label, checked, set: fn(&mut OverlayAppearanceConfig, Option<bool>)| {
        rsx! {
            Check { label, checked, on_change: move |v| edit_appearance(draft, &tab_key(), |a| set(a, Some(v))) }
        }
    };
    let px = move |label, value: f32, max: f32, set: fn(&mut OverlayAppearanceConfig, Option<f32>)| {
        rsx! {
            Slider {
                label,
                value: value as f64,
                min: 0.0,
                max: max as f64,
                suffix: "px",
                on_change: move |v: f64| edit_appearance(draft, &tab_key(), |a| set(a, Some(v as f32))),
            }
        }
    };
    // Whether the overlay has its own value, how to drop it, and the control
    let (custom, reset, control): (bool, fn(&mut OverlayAppearanceConfig), Element) = match row {
        MetricRow::DynamicBackground => (
            o.dynamic_background.is_some(),
            |a| a.overrides.dynamic_background = None,
            rsx! {
                DynamicBackground {
                    checked: m.dynamic_background,
                    on_change: move |v| edit_appearance(draft, &tab_key(), |a| a.overrides.dynamic_background = Some(v)),
                }
            },
        ),
        MetricRow::BackgroundBar => (
            o.show_background_bar.is_some(),
            |a| a.overrides.show_background_bar = None,
            check("Show Background Bar", m.show_background_bar, |a, v| {
                a.overrides.show_background_bar = v
            }),
        ),
        MetricRow::Gradient => (
            o.gradient_intensity.is_some(),
            |a| a.overrides.gradient_intensity = None,
            rsx! {
                PercentSlider {
                    label: "Gradient Intensity",
                    value: m.gradient_intensity,
                    min: 0.0,
                    max: 60.0,
                    step: 2.0,
                    on_change: move |v| edit_appearance(draft, &tab_key(), |a| a.overrides.gradient_intensity = Some(v)),
                }
            },
        ),
        MetricRow::Radius => (
            a.bar_radius.is_some(),
            |a| a.bar_radius = None,
            px(
                "Bar Corner Radius",
                a.bar_radius.unwrap_or(s.metric_bar_radius),
                MAX_BAR_RADIUS,
                |a, v| a.bar_radius = v,
            ),
        ),
        MetricRow::Spacing => (
            a.bar_gap.is_some(),
            |a| a.bar_gap = None,
            px(
                "Bar Spacing",
                a.bar_gap.unwrap_or(s.metric_bar_gap),
                MAX_BAR_GAP,
                |a, v| a.bar_gap = v,
            ),
        ),
        MetricRow::StackFromBottom => (
            o.stack_from_bottom.is_some(),
            |a| a.overrides.stack_from_bottom = None,
            check("Stack from Bottom", m.stack_from_bottom, |a, v| {
                a.overrides.stack_from_bottom = v
            }),
        ),
        MetricRow::ShowEmptyBars => (
            o.show_empty_bars.is_some(),
            |a| a.overrides.show_empty_bars = None,
            check("Show Empty Bars", m.show_empty_bars, |a, v| {
                a.overrides.show_empty_bars = v
            }),
        ),
        MetricRow::IconType => (
            o.class_icon_mode.is_some(),
            |a| a.overrides.class_icon_mode = None,
            rsx! {
                SelectRow {
                    label: "Icon Type",
                    value: icon_mode_key(m.class_icon_mode),
                    options: ICON_MODES.to_vec(),
                    on_change: move |v: String| {
                        edit_appearance(draft, &tab_key(), |a| a.overrides.class_icon_mode = Some(icon_mode_from(&v)))
                    },
                }
            },
        ),
    };

    rsx! {
        Override { custom, on_reset: move |_| edit_appearance(draft, &tab_key(), reset), {control} }
    }
}

/// One metric overlay's overrides of the options above, as rows of the overrides section
#[component]
pub fn MetricOverrideRows(draft: SettingsDraft, tab_key: Signal<String>, list_rows: bool) -> Element {
    use MetricRow::*;
    let rows = [
        DynamicBackground,
        BackgroundBar,
        Gradient,
        Radius,
        Spacing,
        StackFromBottom,
        ShowEmptyBars,
        IconType,
    ];
    rsx! {
        for row in rows.into_iter().filter(|row| list_rows || !matches!(row, StackFromBottom | ShowEmptyBars)) {
            MetricOverrideRow { draft, tab_key, row }
        }
    }
}
