//! PvP scorecard overlay settings tab.

use dioxus::prelude::*;

use super::draft::SettingsDraft;
use super::frame_style::TextColorRow;
use super::widgets::{Check, ColorRow, DynamicBackground, FontScale, Group, Override, ResetRow, Section};

#[component]
pub fn PvpScorecardTab(draft: SettingsDraft, actions: Element) -> Element {
    let s = draft.current();
    let cfg = s.pvp_scorecard.clone();

    rsx! {
        div { class: "settings-section",
            Section { group: Group::Background,
                DynamicBackground { checked: cfg.dynamic_background, on_change: move |v| draft.edit(|s| s.pvp_scorecard.dynamic_background = v) }
            }
            Section { group: Group::Content,
                Check { label: "Show Title", checked: cfg.show_title, on_change: move |v| draft.edit(|s| s.pvp_scorecard.show_title = v) }
            }
            Section { group: Group::Text,
                FontScale { value: cfg.font_scale, on_change: move |v| draft.edit(|s| s.pvp_scorecard.font_scale = v) }
                TextColorRow { draft, overlay: "pvp_scorecard", label: "Value Color" }
                Override {
                    custom: cfg.label_color.is_some(),
                    on_reset: move |_| draft.edit(|s| s.pvp_scorecard.label_color = None),
                    ColorRow {
                        label: "Label Color",
                        value: cfg.label_color.unwrap_or(s.frame_style_for("pvp_scorecard").text_color),
                        on_change: move |v| draft.edit(|s| s.pvp_scorecard.label_color = Some(v)),
                    }
                }
            }
            ResetRow {
                on_reset: move |_| draft.edit(|s| {
                    s.pvp_scorecard = Default::default();
                }),
                actions,
            }
        }
    }
}
