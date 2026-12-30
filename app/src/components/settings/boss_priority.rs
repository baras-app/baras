use dioxus::prelude::*;

use super::draft::SettingsDraft;
use super::frame_style::{FrameRow, StyleRow};
use super::metrics_global::{MetricOverrideRow, MetricRow};
use super::page::Page;
use super::widgets::{BorderRows, Check, ColorRow, OwnRow, SelectRow};

#[component]
pub fn BossPriorityTab(draft: SettingsDraft, tab: Signal<String>, on_open_global: EventHandler<()>) -> Element {
    let cfg = draft.current().boss_priority.clone();
    let direction = if cfg.drain { "drain" } else { "fill" };

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            top: rsx! {
                OwnRow {
                    SelectRow {
                        label: "Countdown Bar",
                        tooltip: "Fill: the bar grows until the boss's next major cast. Drain: it empties toward the cast, like a timer bar.",
                        value: direction.to_string(),
                        options: vec![("fill", "Fill"), ("drain", "Drain")],
                        on_change: move |v: String| draft.edit(|s| s.boss_priority.drain = v == "drain"),
                    }
                }
                MetricOverrideRow { draft, tab_key: tab, row: MetricRow::Spacing }
            },
            show: rsx! {
                Check {
                    label: "Show Ability List",
                    tooltip: "Lists the boss's abilities and cooldowns under the countdown bar.",
                    checked: cfg.show_list,
                    on_change: move |v| draft.edit(|s| s.boss_priority.show_list = v),
                }
                Check {
                    label: "Hide During Downtime",
                    tooltip: "Hide the overlay while the boss can't cast.",
                    checked: cfg.hide_in_downtime,
                    on_change: move |v| draft.edit(|s| s.boss_priority.hide_in_downtime = v),
                }
            },
            look: rsx! {
                StyleRow { draft, tab_key: tab, row: FrameRow::DynamicBackground }
                StyleRow { draft, tab_key: tab, row: FrameRow::Gradient }
                OwnRow {
                    ColorRow { label: "Countdown Bar Color", value: cfg.countdown_color, on_change: move |v| draft.edit(|s| s.boss_priority.countdown_color = v) }
                }
                OwnRow {
                    ColorRow { label: "Highlight Color", value: cfg.highlight_color, on_change: move |v| draft.edit(|s| s.boss_priority.highlight_color = v) }
                }
                BorderRows {
                    label: "Group Border",
                    color_label: "Group Border Color",
                    show: cfg.show_border,
                    color: cfg.border_color,
                    on_show: move |v| draft.edit(|s| s.boss_priority.show_border = v),
                    on_color: move |v| draft.edit(|s| s.boss_priority.border_color = v),
                }
            },
        }
    }
}
