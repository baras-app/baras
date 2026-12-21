//! Building blocks shared by the overlay settings tabs.
//!
//! Every overlay tab is one `Page` (`page.rs`): an untitled size and layout
//! group, then Show, then Look, ending in a fold of the style it shares with
//! All Overlays. Every value row ends in the same fixed unit column, so
//! number boxes, color swatches and dropdowns line up whether or not the row
//! has a unit; a tab wraps its own value rows in `OwnRow` to line them up
//! with the shared (`Override`) rows.

use dioxus::prelude::*;

use crate::components::{NumberInput, Slider};
use crate::types::Color;
use crate::utils::{color_to_hex, parse_hex_color};

use super::{ALL_METRICS_KEY, ALL_OVERLAYS_KEY};

#[component]
pub(super) fn TabButton(
    label: &'static str,
    active: bool,
    onclick: EventHandler<()>,
    #[props(default)] icon: Option<&'static str>,
) -> Element {
    rsx! {
        button {
            class: if active { "tab-btn active" } else { "tab-btn" },
            title: "{label}",
            onclick: move |_| onclick.call(()),
            if let Some(icon) = icon { i { class: "{icon}" } }
            span { class: "tab-label", "{label}" }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Sections
// ─────────────────────────────────────────────────────────────────────────

/// Titled groups of rows inside a card
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Group {
    // An overlay tab (`page.rs`), under its untitled size and layout group
    /// Which parts are shown; timing and clearing
    Show,
    /// Background, colors, borders
    Look,
    // All Metrics
    Background,
    Layout,
    Content,
}

impl Group {
    fn title(self) -> &'static str {
        match self {
            Self::Background => "Background & Colors",
            Self::Layout => "Layout",
            Self::Content => "Content",
            Self::Show => "Show",
            Self::Look => "Look",
        }
    }
}

#[component]
pub(super) fn Section(group: Group, children: Element) -> Element {
    rsx! {
        div { class: "settings-group",
            h4 { "{group.title()}" }
            {children}
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Rows
// ─────────────────────────────────────────────────────────────────────────

/// Label, control(s), then the unit column (empty when there is no unit)
#[component]
pub(super) fn Row(
    label: &'static str,
    #[props(default = "")] tooltip: &'static str,
    #[props(default = "")] unit: &'static str,
    children: Element,
) -> Element {
    rsx! {
        div { class: "setting-row",
            label {
                "{label}"
                if !tooltip.is_empty() {
                    span { class: "help-icon", title: "{tooltip}", "?" }
                }
            }
            {children}
            span { class: "slider-unit", "{unit}" }
        }
    }
}

#[component]
pub(super) fn Check(
    label: &'static str,
    checked: bool,
    #[props(default = "")] tooltip: &'static str,
    on_change: EventHandler<bool>,
) -> Element {
    rsx! {
        label { class: "settings-check",
            input {
                r#type: "checkbox",
                checked,
                onchange: move |e: Event<FormData>| on_change.call(e.checked()),
            }
            "{label}"
            if !tooltip.is_empty() {
                span { class: "help-icon", title: "{tooltip}", "?" }
            }
        }
    }
}

#[component]
pub(super) fn ColorRow(
    label: &'static str,
    value: Color,
    #[props(default = false)] disabled: bool,
    on_change: EventHandler<Color>,
) -> Element {
    rsx! {
        Row { label,
            input {
                r#type: "color",
                class: "color-picker",
                value: "{color_to_hex(&value)}",
                disabled,
                oninput: move |e: Event<FormData>| {
                    if let Some(c) = parse_hex_color(&e.value()) {
                        on_change.call(c);
                    }
                },
            }
        }
    }
}

/// A plain number box (no slider), e.g. a maximum count
#[component]
pub(super) fn NumberRow(
    label: &'static str,
    value: f64,
    min: f64,
    max: f64,
    #[props(default = 1.0)] step: f64,
    #[props(default = "")] unit: &'static str,
    #[props(default = "")] tooltip: &'static str,
    on_change: EventHandler<f64>,
) -> Element {
    rsx! {
        Row { label, unit, tooltip,
            NumberInput { value, min, max, step, on_change }
        }
    }
}

/// A dropdown; `options` are (value, label)
#[component]
pub(super) fn SelectRow(
    label: &'static str,
    value: String,
    options: Vec<(&'static str, &'static str)>,
    #[props(default = "")] tooltip: &'static str,
    #[props(default = false)] disabled: bool,
    on_change: EventHandler<String>,
) -> Element {
    rsx! {
        Row { label, tooltip,
            select {
                value: "{value}",
                disabled,
                onchange: move |e: Event<FormData>| on_change.call(e.value()),
                for (v, l) in options {
                    option { value: v, selected: value == v, "{l}" }
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Rows every overlay repeats
// ─────────────────────────────────────────────────────────────────────────

#[component]
pub(super) fn DynamicBackground(checked: bool, on_change: EventHandler<bool>) -> Element {
    rsx! {
        Check {
            label: "Dynamic Background",
            tooltip: "Background fits displayed content",
            checked,
            on_change,
        }
    }
}

/// An opacity stored as 0-255, as the share `PercentSlider` shows
pub(super) fn alpha_share(alpha: u8) -> f32 {
    f32::from(alpha) / 255.0
}

/// `PercentSlider`'s share back to a 0-255 opacity
pub(super) fn alpha_byte(share: f32) -> u8 {
    (share * 255.0).round() as u8
}

/// A factor edited as a percentage: 0.2 shows as 20%
#[component]
pub(super) fn PercentSlider(
    label: &'static str,
    value: f32,
    min: f64,
    max: f64,
    #[props(default = 5.0)] step: f64,
    #[props(default = "")] tooltip: &'static str,
    #[props(default = false)] disabled: bool,
    on_change: EventHandler<f32>,
) -> Element {
    rsx! {
        Slider {
            label,
            value: (value * 100.0).round() as f64,
            min,
            max,
            step,
            suffix: "%",
            tooltip,
            disabled,
            on_change: move |v: f64| on_change.call(v as f32 / 100.0),
        }
    }
}

/// Font Scale as a percentage of the base size (stored as a factor)
#[component]
pub(super) fn FontScale(value: f32, #[props(default = false)] disabled: bool, on_change: EventHandler<f32>) -> Element {
    rsx! { PercentSlider { label: "Font Scale", value, min: 30.0, max: 300.0, step: 10.0, disabled, on_change } }
}

// ─────────────────────────────────────────────────────────────────────────
// Per-overlay overrides of a global option
// ─────────────────────────────────────────────────────────────────────────

/// The overlay selector, so a row can open the page its value comes from
#[derive(Clone, Copy)]
pub(super) struct StyleNav(pub Signal<String>);

impl StyleNav {
    pub fn open(self, key: &str) {
        let StyleNav(mut tab) = self;
        tab.set(key.to_string());
    }
}

/// One overridable option. Editing the control sets this overlay's own value;
/// a globe marks a row that follows All Overlays (a chart one that follows All
/// Metrics, when `metric`) and opens that page, a reset button one that was changed.
#[component]
pub(super) fn Override(
    custom: bool,
    #[props(default = false)] metric: bool,
    on_reset: EventHandler<()>,
    children: Element,
) -> Element {
    let (icon, follows, target) = match metric {
        true => (
            "fa-solid fa-chart-simple",
            "Following All Metrics. Click to open it.",
            ALL_METRICS_KEY,
        ),
        false => (
            "fa-solid fa-globe",
            "Following All Overlays. Click to open it.",
            ALL_OVERLAYS_KEY,
        ),
    };
    let nav = use_context::<StyleNav>();
    rsx! {
        div { class: if custom { "override-row custom" } else { "override-row" },
            {children}
            if custom {
                button {
                    class: "override-reset",
                    title: "Follow the shared value again",
                    onclick: move |_| on_reset.call(()),
                    i { class: "fa-solid fa-rotate-left" }
                }
            } else {
                button { class: "override-reset override-follow", title: follows, onclick: move |_| nav.open(target),
                    i { class: icon }
                }
            }
        }
    }
}

/// A row with no Global value, in the columns of the `Override` rows around it
#[component]
pub(super) fn OwnRow(children: Element) -> Element {
    rsx! {
        div { class: "override-row custom",
            {children}
            span { class: "override-reset override-global" }
        }
    }
}

/// Bar Border and its color (the color is disabled while the border is off)
#[component]
pub(super) fn BorderRows(
    #[props(default = "Bar Border")] label: &'static str,
    #[props(default = "Bar Border Color")] color_label: &'static str,
    show: bool,
    color: Color,
    on_show: EventHandler<bool>,
    on_color: EventHandler<Color>,
) -> Element {
    rsx! {
        Check { label, checked: show, on_change: on_show }
        OwnRow {
            ColorRow { label: color_label, value: color, disabled: !show, on_change: on_color }
        }
    }
}

/// Reset Style and Reset Position, pinned over the scrolling page
#[component]
pub(super) fn ResetRow(on_reset: EventHandler<()>, actions: Element) -> Element {
    rsx! {
        div { class: "setting-row reset-row",
            button { class: "btn btn-reset", onclick: move |_| on_reset.call(()),
                i { class: "fa-solid fa-rotate-left" }
                span { " Reset Style" }
            }
            {actions}
        }
    }
}
