//! Building blocks shared by the overlay settings tabs.
//!
//! Every tab is laid out from the same sections in the same order
//! (`Group`), and every value row ends in the same fixed unit column, so
//! number boxes, color swatches and dropdowns line up whether or not the
//! row has a unit.

use dioxus::prelude::*;

use crate::components::{NumberInput, Slider};
use crate::types::Color;
use crate::utils::{color_to_hex, parse_hex_color};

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

/// The sections an overlay tab may have. Tabs render the ones they need in
/// this order: Background & Bars, Layout, Content, Text.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Group {
    /// Dynamic background, bar color/gradient, borders
    Background,
    /// Size, count, direction, stacking, spacing, bar or icon mode
    Layout,
    /// Which parts are shown; timing and clearing
    Content,
    /// Font size or scale, font colors
    Text,
    // Tabs laid out by purpose use these four instead
    /// Scale, text size, how many rows
    Size,
    /// Background, border, corners
    Window,
    /// Color, gradient, shape of the bars
    Bars,
    /// What each row shows and how rows stack
    Rows,
}

impl Group {
    fn title(self) -> &'static str {
        match self {
            Self::Background => "Background & Bars",
            Self::Layout => "Layout",
            Self::Content => "Content",
            Self::Text => "Text",
            Self::Size => "Size",
            Self::Window => "Window",
            Self::Bars => "Bars",
            Self::Rows => "Rows",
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
    #[props(default = false)] disabled: bool,
    #[props(default = "")] tooltip: &'static str,
    /// Muted note after the label, e.g. "(bar layout)"
    #[props(default = "")]
    note: &'static str,
    on_change: EventHandler<bool>,
) -> Element {
    rsx! {
        label { class: "settings-check",
            input {
                r#type: "checkbox",
                checked,
                disabled,
                onchange: move |e: Event<FormData>| on_change.call(e.checked()),
            }
            "{label}"
            if !note.is_empty() {
                span { class: "settings-check-note", "{note}" }
            }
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
            tooltip: "Shrink the background to fit what is shown instead of filling the whole window",
            checked,
            on_change,
        }
    }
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

/// One overridable option. Editing the control sets this overlay's own value;
/// a globe marks a row that follows Global, a reset button one that was changed.
#[component]
pub(super) fn Override(custom: bool, on_reset: EventHandler<()>, children: Element) -> Element {
    rsx! {
        div { class: if custom { "override-row custom" } else { "override-row" },
            {children}
            if custom {
                button {
                    class: "override-reset",
                    title: "Follow the Global value again",
                    onclick: move |_| on_reset.call(()),
                    i { class: "fa-solid fa-rotate-left" }
                }
            } else {
                span { class: "override-reset override-global", title: "Follows the Global tab",
                    i { class: "fa-solid fa-globe" }
                }
            }
        }
    }
}

/// Divides a card on a by-purpose tab: the overlay's own options above, the
/// ones it shares with the Global tab below
#[component]
pub(super) fn SharedStyle() -> Element {
    rsx! {
        h5 { class: "override-group",
            i { class: "fa-solid fa-globe" }
            " Shared Style"
            span { class: "settings-check-note", "follows Global until changed" }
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

/// Show Border and its color (the color is disabled while the border is off)
#[component]
pub(super) fn BorderRows(
    show: bool,
    color: Color,
    /// Note on the checkbox when it only applies in one mode, e.g. "(bar layout)"
    #[props(default = "")]
    note: &'static str,
    /// Both rows off, e.g. outside bar layout
    #[props(default = false)]
    disabled: bool,
    on_show: EventHandler<bool>,
    on_color: EventHandler<Color>,
) -> Element {
    rsx! {
        Check { label: "Show Border", checked: show, note, disabled, on_change: on_show }
        ColorRow { label: "Border Color", value: color, disabled: disabled || !show, on_change: on_color }
    }
}

/// Reset Style plus the tab's own actions: at the bottom of a tab, or `pinned`
/// to the top of the scrolling page when it is the tab's first element
#[component]
pub(super) fn ResetRow(on_reset: EventHandler<()>, actions: Element, #[props(default)] pinned: bool) -> Element {
    rsx! {
        div { class: if pinned { "setting-row reset-row reset-row-pinned" } else { "setting-row reset-row" },
            button { class: "btn btn-reset", onclick: move |_| on_reset.call(()),
                i { class: "fa-solid fa-rotate-left" }
                span { " Reset Style" }
            }
            {actions}
        }
    }
}
