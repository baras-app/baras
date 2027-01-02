use dioxus::prelude::*;

use crate::types::{MetricType, OverlayAppearanceConfig};
use baras_types::MAX_METRIC_ENTRIES;
use baras_types::metric_template::{MetricVar, PRESETS};

use super::draft::{SettingsDraft, appearance_for, edit_appearance};
use super::frame_style::{FrameRow, StyleRow};
use super::page::Page;
use super::widgets::{Check, ColorRow, NumberRow, OwnRow, Row, SelectRow};

const CUSTOM: &str = "custom";

fn own_placeholder_group(tab_key: &str) -> &'static str {
    use MetricType as M;
    match MetricType::from_config_key(tab_key) {
        Some(M::Dps | M::EDps | M::BossDps) => "Damage",
        Some(M::Hps | M::EHps) => "Healing",
        Some(M::Dtps | M::IncomingDamage) => "Damage Taken",
        Some(M::Htps) => "Healing Received",
        Some(M::Tps | M::Apm | M::Interrupts) | None => "Other",
    }
}

#[component]
pub fn MetricTab(
    draft: SettingsDraft,
    tab_key: String,
    tab: Signal<String>,
    on_open_global: EventHandler<()>,
) -> Element {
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
    let (tab_color, tab_max) = (tab_key.clone(), tab_key.clone());

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            top: rsx! {
                Check {
                    label: "Shrink to Fit",
                    tooltip: "Shrink rows below Scale when needed to fit more players in the window",
                    checked: a.shrink_to_fit,
                    on_change: check(|a, v| a.shrink_to_fit = v),
                }
                OwnRow {
                    NumberRow {
                        label: "Max Entries",
                        tooltip: "The most rows shown while shrinking to fit",
                        value: a.max_entries as f64,
                        min: 1.0,
                        max: MAX_METRIC_ENTRIES as f64,
                        disabled: !a.shrink_to_fit,
                        on_change: move |v: f64| edit_appearance(draft, &tab_max, |a| a.max_entries = v as u8),
                    }
                }
                Check {
                    label: "Always Show Yourself",
                    tooltip: "When you are cut from the list, you take the last row, with your rank",
                    checked: a.always_show_self,
                    on_change: check(|a, v| a.always_show_self = v),
                }
                Check {
                    label: "Show Rank",
                    tooltip: "Number each row by its place, like \"1. Name\"",
                    checked: a.show_rank,
                    on_change: check(|a, v| a.show_rank = v),
                }
            },
            show: rsx! {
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
            },
            look: rsx! {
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
                    p { class: "hint", "One Bar Color is on in All Overlays, so this color and class colors are not used." }
                }
                StyleRow { draft, tab_key: tab, row: FrameRow::Gradient }
            },
        }
    }
}
