//! Boss priority overlay settings tab.

use dioxus::prelude::*;

use super::draft::SettingsDraft;
use super::frame_style::TextColorRow;
use super::widgets::{BorderRows, Check, ColorRow, DynamicBackground, FontScale, Group, ResetRow, Section, SelectRow};

#[component]
pub fn BossPriorityTab(draft: SettingsDraft, actions: Element) -> Element {
    let cfg = draft.current().boss_priority.clone();
    let direction = if cfg.drain { "drain" } else { "fill" };

    rsx! {
        div { class: "settings-section",
            Section { group: Group::Background,
                DynamicBackground { checked: cfg.dynamic_background, on_change: move |v| draft.edit(|s| s.boss_priority.dynamic_background = v) }
                Check { label: "Gradient Bars", checked: cfg.bar_gradient, on_change: move |v| draft.edit(|s| s.boss_priority.bar_gradient = v) }
                ColorRow { label: "Countdown Bar Color", value: cfg.countdown_color, on_change: move |v| draft.edit(|s| s.boss_priority.countdown_color = v) }
                ColorRow { label: "Highlight Color", value: cfg.highlight_color, on_change: move |v| draft.edit(|s| s.boss_priority.highlight_color = v) }
                BorderRows {
                    show: cfg.show_border,
                    color: cfg.border_color,
                    on_show: move |v| draft.edit(|s| s.boss_priority.show_border = v),
                    on_color: move |v| draft.edit(|s| s.boss_priority.border_color = v),
                }
            }
            Section { group: Group::Layout,
                SelectRow {
                    label: "Countdown Bar",
                    tooltip: "Fill: the bar grows until the boss's next major cast. Drain: it empties toward the cast, like a timer bar.",
                    value: direction.to_string(),
                    options: vec![("fill", "Fill"), ("drain", "Drain")],
                    on_change: move |v: String| draft.edit(|s| s.boss_priority.drain = v == "drain"),
                }
            }
            Section { group: Group::Content,
                Check {
                    label: "Show Ability List",
                    tooltip: "The boss's abilities under the countdown bar, in the order its AI picks them, each with its cooldown. Off: only the countdown bar.",
                    checked: cfg.show_list,
                    on_change: move |v| draft.edit(|s| s.boss_priority.show_list = v),
                }
                Check {
                    label: "Hide During Downtime",
                    tooltip: "Show nothing while the boss can't cast any of its abilities, such as a phase it sits out. Off: his abilities stay listed, dimmed, until he returns.",
                    checked: cfg.hide_in_downtime,
                    on_change: move |v| draft.edit(|s| s.boss_priority.hide_in_downtime = v),
                }
            }
            Section { group: Group::Text,
                FontScale { value: cfg.font_scale, on_change: move |v| draft.edit(|s| s.boss_priority.font_scale = v) }
                TextColorRow { draft, overlay: "boss_priority" }
            }
            ResetRow {
                on_reset: move |_| draft.edit(|s| {
                    s.boss_priority = Default::default();
                }),
                actions,
            }
        }
    }
}
