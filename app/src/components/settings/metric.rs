//! Settings tab shared by every metric overlay (DPS, HPS, ...), keyed by its config key.
//! Laid out by purpose: the overlay's own options and its overrides of the Global tab
//! sit together under what they change.

use dioxus::prelude::*;

use crate::types::OverlayAppearanceConfig;
use baras_types::metric_template::{MetricVar, PRESETS};

use super::draft::{SettingsDraft, appearance_for, edit_appearance};
use super::frame_style::{FontOverrideRow, FrameOverrideRow, FrameRow, ScaleRow, TextColorRow, WINDOW_ROWS};
use super::metrics_global::{MetricOverrideRow, MetricRow};
use super::widgets::{Check, ColorRow, Group, NumberRow, OwnRow, ResetRow, Row, Section, SelectRow, SharedStyle};

/// Preset dropdown value when the template matches none of `PRESETS`
const CUSTOM: &str = "custom";

/// The placeholder group for this overlay's own metric, listed after "This Overlay"
fn own_placeholder_group(tab_key: &str) -> &'static str {
    match tab_key {
        "dps" | "edps" | "bossdps" => "Damage",
        "hps" | "ehps" => "Healing",
        "dtps" | "incoming_damage" => "Damage Taken",
        "abs" => "Healing Received",
        _ => "Other",
    }
}

#[component]
pub fn MetricTab(draft: SettingsDraft, tab_key: String, tab: Signal<String>, actions: Element) -> Element {
    let settings = draft.current();
    let a = appearance_for(&settings, &tab_key);
    let check = |f: fn(&mut OverlayAppearanceConfig, bool)| {
        let tab = tab_key.clone();
        move |v: bool| edit_appearance(draft, &tab, |a| f(a, v))
    };
    let color = |f: fn(&mut OverlayAppearanceConfig, crate::types::Color)| {
        let tab = tab_key.clone();
        move |v| edit_appearance(draft, &tab, |a| f(a, v))
    };
    let (tab_max, tab_reset) = (tab_key.clone(), tab_key.clone());
    let (tab_template, tab_preset) = (tab_key.clone(), tab_key.clone());
    // Custom picked on this tab: keep the template field open even while it matches a preset
    let mut custom_for: Signal<Option<String>> = use_signal(|| None);
    let preset = PRESETS
        .iter()
        .find(|(t, _)| *t == a.template)
        .map_or(CUSTOM, |(t, _)| *t);
    let is_custom = preset == CUSTOM || custom_for().as_deref() == Some(tab_key.as_str());
    let own_group = own_placeholder_group(&tab_key);
    let tab_insert = tab_key.clone();

    let color_mode = if a.use_class_color { "class" } else { "one" };
    let tab_color = tab_key.clone();

    rsx! {
        ResetRow {
            // The global overrides are not this tab's style, so they survive
            on_reset: move |_| draft.edit(|s| {
                let mut default = s.default_appearances.get(&tab_reset).cloned().unwrap_or_default();
                if let Some(current) = s.appearances.get(&tab_reset) {
                    default.overrides = current.overrides;
                    default.bar_gap = current.bar_gap;
                    default.bar_radius = current.bar_radius;
                }
                s.appearances.insert(tab_reset.clone(), default);
            }),
            actions,
            pinned: true,
        }
        div { class: "settings-section",
            Section { group: Group::Size,
                ScaleRow { draft, tab_key: tab }
                OwnRow {
                    NumberRow {
                        label: "Max Displayed",
                        tooltip: "The most rows shown. Fewer show when the window is too short for them.",
                        value: a.max_entries as f64,
                        min: 1.0,
                        max: 16.0,
                        on_change: move |v: f64| edit_appearance(draft, &tab_max, |a| a.max_entries = v as u8),
                    }
                }
                Check {
                    label: "Always Show Yourself",
                    tooltip: "When you are cut from the list, you take the last row, with your rank",
                    checked: a.always_show_self,
                    on_change: check(|a, v| a.always_show_self = v),
                }
                SharedStyle {}
                FrameOverrideRow { draft, tab_key: tab, row: FrameRow::FontScale }
            }
        }
        div { class: "settings-section",
            Section { group: Group::Window,
                SharedStyle {}
                FrameOverrideRow { draft, tab_key: tab, row: FrameRow::Opacity }
                MetricOverrideRow { draft, tab_key: tab, row: MetricRow::DynamicBackground }
                details { class: "collapsible",
                    summary { class: "collapsible-summary", "More" }
                    for row in WINDOW_ROWS {
                        FrameOverrideRow { draft, tab_key: tab, row }
                    }
                }
            }
        }
        div { class: "settings-section",
            Section { group: Group::Bars,
                OwnRow {
                    SelectRow {
                        label: "Bar Color",
                        value: color_mode.to_string(),
                        options: vec![("class", "Class Colors"), ("one", "One Color")],
                        on_change: move |v: String| edit_appearance(draft, &tab_color, |a| a.use_class_color = v == "class"),
                    }
                }
                if !a.use_class_color {
                    OwnRow {
                        ColorRow { label: "Color", value: a.bar_color, on_change: color(|a, v| a.bar_color = v) }
                    }
                }
                if draft.current().frame_style.bar_color.is_some() {
                    p { class: "hint", "One Bar Color is on in the Global tab, so this color and class colors are not used." }
                }
                Check { label: "Gradient Bars", checked: a.bar_gradient, on_change: check(|a, v| a.bar_gradient = v) }
                SharedStyle {}
                if a.bar_gradient {
                    MetricOverrideRow { draft, tab_key: tab, row: MetricRow::Gradient }
                }
                MetricOverrideRow { draft, tab_key: tab, row: MetricRow::Radius }
                MetricOverrideRow { draft, tab_key: tab, row: MetricRow::Spacing }
                FrameOverrideRow { draft, tab_key: tab, row: FrameRow::ContentOpacity }
                details { class: "collapsible",
                    summary { class: "collapsible-summary", "More" }
                    FrameOverrideRow { draft, tab_key: tab, row: FrameRow::BarOutline }
                    MetricOverrideRow { draft, tab_key: tab, row: MetricRow::BackgroundBar }
                    MetricOverrideRow { draft, tab_key: tab, row: MetricRow::IconType }
                }
            }
        }
        div { class: "settings-section",
            Section { group: Group::Rows,
                OwnRow {
                    SelectRow {
                        label: "Row Text",
                        tooltip: "What each row shows beside the name. Pick Custom to write your own from placeholders.",
                        value: (if is_custom { CUSTOM } else { preset }).to_string(),
                        options: PRESETS.iter().copied().chain([(CUSTOM, "Custom")]).collect::<Vec<_>>(),
                        on_change: move |v: String| {
                            if v == CUSTOM {
                                custom_for.set(Some(tab_preset.clone()));
                            } else {
                                custom_for.set(None);
                                edit_appearance(draft, &tab_preset, |a| a.template = v);
                            }
                        },
                    }
                }
                if is_custom {
                    Row {
                        label: "Template",
                        tooltip: "Text shown beside each name. Placeholders in braces are replaced with values; a | splits it into a center and a right column.",
                        input {
                            r#type: "text",
                            class: "template-input",
                            value: "{a.template}",
                            oninput: move |e: Event<FormData>| edit_appearance(draft, &tab_template, |a| a.template = e.value()),
                        }
                    }
                    details { class: "collapsible",
                        summary { class: "collapsible-summary", "Placeholders" }
                        p { class: "hint", "Click one to add it to the template. Example: {{total}} | {{rate}} ({{pct}})" }
                        for (group, vars) in MetricVar::GROUPS.iter().filter(|(g, _)| *g == "This Overlay" || *g == own_group) {
                            h5 { class: "placeholder-group", "{group}" }
                            div { class: "placeholder-list",
                                for (name, _, description) in vars.iter() {
                                    button {
                                        class: "placeholder-name",
                                        title: "Add to the template",
                                        onclick: {
                                            let tab = tab_insert.clone();
                                            move |_| edit_appearance(draft, &tab, |a| {
                                                a.template.push_str(&format!("{{{name}}}"));
                                            })
                                        },
                                        "{{{name}}}"
                                    }
                                    span { class: "placeholder-description", "{description}" }
                                }
                            }
                        }
                    }
                }
                Check { label: "Show Header", checked: a.show_header, on_change: check(|a, v| a.show_header = v) }
                Check { label: "Show Footer", checked: a.show_footer, on_change: check(|a, v| a.show_footer = v) }
                SharedStyle {}
                TextColorRow { draft, overlay: tab_key.clone() }
                MetricOverrideRow { draft, tab_key: tab, row: MetricRow::StackFromBottom }
                details { class: "collapsible",
                    summary { class: "collapsible-summary", "More" }
                    MetricOverrideRow { draft, tab_key: tab, row: MetricRow::ShowEmptyBars }
                    FontOverrideRow { draft, tab_key: tab }
                }
            }
        }
    }
}
