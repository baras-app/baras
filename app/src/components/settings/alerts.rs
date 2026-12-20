//! Alerts overlay settings tab.

use dioxus::prelude::*;

use crate::components::Slider;

use super::draft::SettingsDraft;
use super::page::Page;
use super::widgets::{Check, DynamicBackground, OwnRow, Row};

#[component]
pub fn AlertsTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    let s = draft.current();
    let cfg = s.alerts_overlay.clone();

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            top: rsx! {
                OwnRow {
                    Slider {
                        label: "Font Size",
                        value: cfg.font_size as f64,
                        min: 8.0,
                        max: 24.0,
                        suffix: "px",
                        on_change: move |v: f64| draft.edit(|s| s.alerts_overlay.font_size = (v as u8).clamp(8, 24)),
                    }
                }
                OwnRow {
                    Row { label: "Max Displayed",
                        select {
                            class: "input-inline",
                            value: "{cfg.max_display}",
                            onchange: move |e: Event<FormData>| {
                                if let Ok(val) = e.value().parse::<u8>() {
                                    draft.edit(|s| s.alerts_overlay.max_display = val.clamp(1, 10));
                                }
                            },
                            for n in 1..=10u8 {
                                option { value: "{n}", selected: cfg.max_display == n, "{n}" }
                            }
                        }
                    }
                }
            },
            show: rsx! {
                Check { label: "Show Icons", checked: cfg.show_icons, on_change: move |v| draft.edit(|s| s.alerts_overlay.show_icons = v) }
                OwnRow {
                    Slider {
                        label: "Display Duration",
                        value: cfg.default_duration as f64,
                        min: 1.0,
                        max: 15.0,
                        step: 0.5,
                        suffix: "s",
                        on_change: move |v: f64| draft.edit(|s| s.alerts_overlay.default_duration = (v as f32).clamp(1.0, 15.0)),
                    }
                }
                OwnRow {
                    Slider {
                        label: "Fade Duration",
                        value: cfg.fade_duration as f64,
                        min: 0.0,
                        max: 3.0,
                        step: 0.5,
                        suffix: "s",
                        on_change: move |v: f64| draft.edit(|s| s.alerts_overlay.fade_duration = (v as f32).clamp(0.0, 3.0)),
                    }
                }
            },
            look: rsx! {
                Check {
                    label: "Window Background and Border",
                    tooltip: "Off: alerts show as text only, whatever the Global style or a preset sets",
                    checked: cfg.show_window,
                    on_change: move |v| draft.edit(|s| s.alerts_overlay.show_window = v),
                }
                if cfg.show_window {
                    DynamicBackground { checked: cfg.dynamic_background, on_change: move |v| draft.edit(|s| s.alerts_overlay.dynamic_background = v) }
                }
                p { class: "hint",
                    i { class: "fa-solid fa-info-circle" }
                    " Per-alert colors are set on each alert timer in the Encounter Builder."
                }
            },
        }
    }
}
