//! Raid challenges overlay settings tab.

use dioxus::prelude::*;

use crate::types::ChallengeLayout;

use super::draft::{SettingsDraft, appearance_for, edit_appearance};
use super::frame_style::{FrameOverrideRow, FrameRow};
use super::page::Page;
use super::widgets::{Check, ColorRow, OwnRow, SelectRow};

/// Config key; also the key of its bar style in the shared metric appearances
const KEY: &str = "challenges";
const CARD_COUNTS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];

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
                    SelectRow {
                        label: "Cards",
                        tooltip: "Move mode shows this many full cards, so you can size the window to fit them.",
                        value: cfg.cards.to_string(),
                        options: CARD_COUNTS.iter().map(|n| (*n, *n)).collect::<Vec<_>>(),
                        on_change: move |v: String| {
                            if let Ok(n) = v.parse::<u8>() {
                                draft.edit(|s| s.challenge_overlay.cards = n.clamp(1, 8));
                            }
                        },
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
                FrameOverrideRow { draft, tab_key: tab, row: FrameRow::Gradient }
            },
        }
    }
}
