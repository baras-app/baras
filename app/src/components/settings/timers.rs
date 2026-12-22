use baras_types::{MAX_TIMER_EMPHASIS_SECS, TIMER_FLASH_ENABLED};
use dioxus::prelude::*;

use crate::components::Slider;
use crate::types::{LeadIn, OverlaySettings, TimerOverlayConfig};

use super::draft::SettingsDraft;
use super::frame_style::{FrameRow, StyleRow};
use super::page::Page;
use super::widgets::{Check, OwnRow, SelectRow};

/// "Within" starts here when picked
const DEFAULT_WITHIN_SECS: u16 = 15;

#[derive(Clone, Copy, PartialEq)]
pub enum TimerGroup {
    A,
    B,
    Focus,
}

impl TimerGroup {
    fn config(self, s: &OverlaySettings) -> &TimerOverlayConfig {
        match self {
            Self::A => &s.timers_a_overlay,
            Self::B => &s.timers_b_overlay,
            Self::Focus => &s.timers_focus_overlay,
        }
    }

    fn config_mut(self, s: &mut OverlaySettings) -> &mut TimerOverlayConfig {
        match self {
            Self::A => &mut s.timers_a_overlay,
            Self::B => &mut s.timers_b_overlay,
            Self::Focus => &mut s.timers_focus_overlay,
        }
    }
}

#[component]
pub fn TimersTab(
    draft: SettingsDraft,
    group: TimerGroup,
    tab: Signal<String>,
    on_open_global: EventHandler<()>,
) -> Element {
    let current_settings = draft.current();
    let cfg = group.config(&current_settings).clone();
    let set = move |f: fn(&mut TimerOverlayConfig, bool)| move |v: bool| draft.edit(|s| f(group.config_mut(s), v));

    rsx! {
        Page {
            draft,
            tab_key: tab,
            on_open_global,
            top: rsx! {
                Check { label: "Stack from Bottom", checked: cfg.stack_from_bottom, on_change: set(|c, v| c.stack_from_bottom = v) }
            },
            show: rsx! {
                if group == TimerGroup::Focus {
                    OwnRow {
                        Slider {
                            label: "Show Within",
                            tooltip: "Timers appear here this long before zero.",
                            value: cfg.focus_secs() as f64,
                            min: 3.0,
                            max: 15.0,
                            step: 1.0,
                            suffix: "s",
                            on_change: move |v: f64| draft.edit(|s| group.config_mut(s).lead_in = LeadIn::Within(v as u16)),
                        }
                    }
                } else {
                    OwnRow {
                        SelectRow {
                            label: "Bar Lead-in",
                            tooltip: "How early bars appear. A lead-in set in the Encounter Builder wins.",
                            value: match cfg.lead_in {
                                LeadIn::AsDesigned => "designed",
                                LeadIn::ShowAll => "all",
                                LeadIn::Within(_) => "within",
                            }.to_string(),
                            options: vec![("designed", "As Designed"), ("all", "Show All"), ("within", "Within…")],
                            on_change: move |v: String| draft.edit(|s| {
                                group.config_mut(s).lead_in = match v.as_str() {
                                    "all" => LeadIn::ShowAll,
                                    "within" => LeadIn::Within(DEFAULT_WITHIN_SECS),
                                    _ => LeadIn::AsDesigned,
                                }
                            }),
                        }
                    }
                    if let LeadIn::Within(secs) = cfg.lead_in {
                        OwnRow {
                            Slider {
                                label: "Show Within",
                                tooltip: "Bars appear this long before zero.",
                                value: secs as f64,
                                min: 5.0,
                                max: 60.0,
                                step: 5.0,
                                suffix: "s",
                                on_change: move |v: f64| draft.edit(|s| group.config_mut(s).lead_in = LeadIn::Within(v as u16)),
                            }
                        }
                    }
                }
                if TIMER_FLASH_ENABLED {
                    OwnRow {
                        Slider {
                            label: "Flash at",
                            tooltip: "Flash a timer at this many seconds left. 0 is off. Needs Animations.",
                            value: cfg.emphasize_under_secs as f64,
                            min: 0.0,
                            max: MAX_TIMER_EMPHASIS_SECS as f64,
                            suffix: "s",
                            on_change: move |v: f64| draft.edit(|s| group.config_mut(s).emphasize_under_secs = v as f32),
                        }
                    }
                }
            },
            look: rsx! {
                StyleRow { draft, tab_key: tab, row: FrameRow::DynamicBackground }
                StyleRow { draft, tab_key: tab, row: FrameRow::Gradient }
            },
        }
    }
}
