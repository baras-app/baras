//! Timer overlay settings tab, shared by groups A and B.

use baras_types::{MAX_TIMER_EMPHASIS_SECS, TIMER_FLASH_ENABLED};
use dioxus::prelude::*;

use crate::components::Slider;
use crate::types::{LeadIn, OverlaySettings, TimerOverlayConfig};

use super::draft::SettingsDraft;
use super::widgets::{BorderRows, Check, ColorRow, DynamicBackground, FontScale, Group, ResetRow, Section, SelectRow};

/// "Within" starts here when picked
const DEFAULT_WITHIN_SECS: u16 = 15;

/// Which of the timer overlays this tab edits
#[derive(Clone, Copy, PartialEq)]
pub enum TimerGroup {
    A,
    B,
}

impl TimerGroup {
    fn config(self, s: &OverlaySettings) -> &TimerOverlayConfig {
        match self {
            Self::A => &s.timers_a_overlay,
            Self::B => &s.timers_b_overlay,
        }
    }

    fn config_mut(self, s: &mut OverlaySettings) -> &mut TimerOverlayConfig {
        match self {
            Self::A => &mut s.timers_a_overlay,
            Self::B => &mut s.timers_b_overlay,
        }
    }
}

#[component]
pub fn TimersTab(draft: SettingsDraft, group: TimerGroup, actions: Element) -> Element {
    let current_settings = draft.current();
    let cfg = group.config(&current_settings).clone();
    let set = move |f: fn(&mut TimerOverlayConfig, bool)| move |v: bool| draft.edit(|s| f(group.config_mut(s), v));

    rsx! {
        div { class: "settings-section",
            Section { group: Group::Background,
                DynamicBackground { checked: cfg.dynamic_background, on_change: set(|c, v| c.dynamic_background = v) }
                Check { label: "Gradient Bars", checked: cfg.bar_gradient, on_change: set(|c, v| c.bar_gradient = v) }
                BorderRows {
                    show: cfg.show_border,
                    color: cfg.border_color,
                    on_show: set(|c, v| c.show_border = v),
                    on_color: move |v| draft.edit(|s| group.config_mut(s).border_color = v),
                }
            }
            Section { group: Group::Layout,
                Check { label: "Stack from Bottom", checked: cfg.stack_from_bottom, on_change: set(|c, v| c.stack_from_bottom = v) }
            }
            Section { group: Group::Content,
                SelectRow {
                    label: "Bar Lead-in",
                    tooltip: "When bars appear. As designed: each timer's own lead-in. A lead-in you set on a timer in the encounter editor always wins.",
                    value: match cfg.lead_in {
                        LeadIn::AsDesigned => "designed",
                        LeadIn::ShowAll => "all",
                        LeadIn::Within(_) => "within",
                    }.to_string(),
                    options: vec![("designed", "As designed"), ("all", "Show all"), ("within", "Within…")],
                    on_change: move |v: String| draft.edit(|s| {
                        group.config_mut(s).lead_in = match v.as_str() {
                            "all" => LeadIn::ShowAll,
                            "within" => LeadIn::Within(DEFAULT_WITHIN_SECS),
                            _ => LeadIn::AsDesigned,
                        }
                    }),
                }
                if let LeadIn::Within(secs) = cfg.lead_in {
                    Slider {
                        label: "Show Within",
                        tooltip: "No bar appears earlier than this before zero. Bars that normally show from the start appear here.",
                        value: secs as f64,
                        min: 5.0,
                        max: 60.0,
                        step: 5.0,
                        suffix: "s",
                        on_change: move |v: f64| draft.edit(|s| group.config_mut(s).lead_in = LeadIn::Within(v as u16)),
                    }
                }
                Check {
                    label: "Highlight Next Cast",
                    tooltip: "Outline the boss's next cast in gold with a NEXT tab, when it is one of several equal-priority casts",
                    checked: cfg.highlight_next,
                    on_change: set(|c, v| c.highlight_next = v),
                }
                div { class: "timer-legend",
                    div { class: "timer-legend-item",
                        span { class: "timer-legend-sample", span { class: "timer-legend-tab", "6.2" } }
                        span { class: "timer-legend-text", "Outlined block: the boss will cast one of these; the countdown is when" }
                    }
                    if cfg.highlight_next {
                        div { class: "timer-legend-item",
                            span { class: "timer-legend-sample is-next", span { class: "timer-legend-tab", "NEXT" } }
                            span { class: "timer-legend-text", "Gold NEXT: the boss's next cast" }
                        }
                    }
                }
            }
            if TIMER_FLASH_ENABLED {
                Section { group: Group::Content,
                    Slider {
                        label: "Flash at",
                        tooltip: "A timer's outline flashes once when it has this many seconds left, one timer at a time. 0 turns it off. Needs Animations (Global tab).",
                        value: cfg.emphasize_under_secs as f64,
                        min: 0.0,
                        max: MAX_TIMER_EMPHASIS_SECS as f64,
                        suffix: "s",
                        on_change: move |v: f64| draft.edit(|s| group.config_mut(s).emphasize_under_secs = v as f32),
                    }
                }
            }
            Section { group: Group::Text,
                FontScale { value: cfg.font_scale, on_change: move |v| draft.edit(|s| group.config_mut(s).font_scale = v) }
                ColorRow { label: "Font Color", value: cfg.font_color, on_change: move |v| draft.edit(|s| group.config_mut(s).font_color = v) }
            }
            ResetRow {
                on_reset: move |_| draft.edit(|s| {
                    *group.config_mut(s) = TimerOverlayConfig::default();
                }),
                actions,
            }
        }
    }
}
