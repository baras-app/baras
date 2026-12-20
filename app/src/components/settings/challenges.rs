//! Raid challenges overlay settings tab.

use dioxus::prelude::*;

use crate::types::ChallengeLayout;

use super::draft::{SettingsDraft, appearance_for, edit_appearance};
use super::page::Page;
use super::widgets::{Check, ColorRow, OwnRow, Row, SelectRow};

/// Config key; also the key of its bar style in the shared metric appearances
const KEY: &str = "challenges";

#[component]
pub fn ChallengesTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    let s = draft.current();
    let cfg = s.challenge_overlay.clone();
    let a = appearance_for(&s, KEY);
    let horizontal = matches!(cfg.layout, ChallengeLayout::Horizontal);
    let direction = if horizontal { "horizontal" } else { "vertical" }.to_string();
    let stack_from = if cfg.stack_from_end { "end" } else { "start" }.to_string();
    let stack_options = if horizontal {
        vec![("start", "Left"), ("end", "Right")]
    } else {
        vec![("start", "Top"), ("end", "Bottom")]
    };

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            top: rsx! {
                OwnRow {
                    SelectRow {
                        label: "Direction",
                        value: direction,
                        options: vec![("vertical", "Vertical (Stacked)"), ("horizontal", "Horizontal (Side-by-Side)")],
                        on_change: move |v: String| draft.edit(|s| {
                            s.challenge_overlay.layout = if v == "horizontal" { ChallengeLayout::Horizontal } else { ChallengeLayout::Vertical };
                        }),
                    }
                }
                OwnRow {
                    Row { label: "Max Displayed",
                        select {
                            value: "{cfg.max_display}",
                            onchange: move |e: Event<FormData>| {
                                if let Ok(val) = e.value().parse::<u8>() {
                                    draft.edit(|s| s.challenge_overlay.max_display = val.clamp(1, 8));
                                }
                            },
                            for n in 1..=8u8 {
                                option { value: "{n}", selected: cfg.max_display == n, "{n}" }
                            }
                        }
                    }
                }
                OwnRow {
                    Row {
                        label: "Sized to Fit",
                        tooltip: "Cards are sized to fit this many. More than this and they shrink.",
                        select {
                            onchange: move |e: Event<FormData>| {
                                if let Ok(val) = e.value().parse::<u8>() {
                                    draft.edit(|s| s.challenge_overlay.visible_challenges = val.min(8));
                                }
                            },
                            option { value: "0", selected: cfg.visible_challenges == 0, "Auto (Fill Window)" }
                            for n in 1..=8u8 {
                                option { value: "{n}", selected: cfg.visible_challenges == n, "{n}" }
                            }
                        }
                    }
                }
                OwnRow {
                    SelectRow {
                        label: "Stack From",
                        tooltip: "Which edge challenge cards are anchored to when they don't fill the window.",
                        value: stack_from,
                        options: stack_options,
                        on_change: move |v: String| draft.edit(|s| s.challenge_overlay.stack_from_end = v == "end"),
                    }
                }
            },
            show: rsx! {
                Check { label: "Show Footer", checked: a.show_footer, on_change: move |v| edit_appearance(draft, KEY, |a| a.show_footer = v) }
                Check { label: "Show Duration", checked: a.show_duration, on_change: move |v| edit_appearance(draft, KEY, |a| a.show_duration = v) }
                p { class: "hint",
                    i { class: "fa-solid fa-info-circle" }
                    " Per-challenge settings (columns, color, enabled) are configured in the Encounter Builder."
                }
            },
            look: rsx! {
                OwnRow {
                    ColorRow { label: "Bar Color", value: a.bar_color, on_change: move |v| edit_appearance(draft, KEY, |a| a.bar_color = v) }
                }
                Check { label: "Color Bars by Class", checked: a.use_class_color, on_change: move |v| edit_appearance(draft, KEY, |a| a.use_class_color = v) }
                Check { label: "Gradient Bars", checked: a.bar_gradient, on_change: move |v| edit_appearance(draft, KEY, |a| a.bar_gradient = v) }
            },
        }
    }
}
