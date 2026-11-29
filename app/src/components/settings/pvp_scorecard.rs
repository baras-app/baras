//! PvP scorecard overlay settings tab.

use dioxus::prelude::*;

use super::draft::SettingsDraft;
use super::widgets::{Check, ColorRow, DynamicBackground, FontScale, Group, ResetRow, Section};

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
                ColorRow { label: "Value Color", value: cfg.font_color, on_change: move |v| draft.edit(|s| s.pvp_scorecard.font_color = v) }
                ColorRow { label: "Label Color", value: cfg.label_color, on_change: move |v| draft.edit(|s| s.pvp_scorecard.label_color = v) }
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
