//! The page of every overlay tab: one card read in the order
//! an overlay is set up (size and layout, what it shows, how it looks). A tab
//! supplies only its own rows; the rows shared with All Overlays are placed
//! here, so they are the same on every page.

use baras_types::OverlayType;
use dioxus::prelude::*;

use crate::types::OverlaySettings;

use super::ALL_METRICS_KEY;
use super::draft::{SettingsDraft, appearance_for};
use super::frame_style::{FontOverrideRow, FrameOverrideRow, FrameRow, ScaleRow, TextColorRow, WINDOW_ROWS};
use super::metrics_global::{MetricOverrideRow, MetricRow};
use super::widgets::{Group, Section, StyleNav};

/// What the shell places for one overlay kind
#[derive(Clone, Copy)]
struct Shared {
    font_scale: bool,
    /// Follows the shared metric options (metric overlays and Challenges)
    metric: bool,
    /// Metric rows of a player list; Challenge cards stack their own way and list only contributors
    list_rows: bool,
    /// A plain Font Color row in the fold. Personal and PvP Scorecard pair theirs
    /// with a label color under Look; the rest have no text color of their own
    font_color: bool,
}

impl Shared {
    fn of(key: &str) -> Self {
        use OverlayType::*;
        let kind = OverlayType::from_config_key(key);
        let list_rows = matches!(kind, Some(Metric(_)));
        Self {
            font_scale: kind.is_some_and(|kind| kind.has_font_scale()),
            metric: list_rows || kind == Some(Challenges),
            list_rows,
            font_color: matches!(
                kind,
                Some(
                    Metric(_)
                        | Challenges
                        | TimersA
                        | TimersB
                        | DotTracker
                        | AbilityCast
                        | BossPriority
                        | CombatTime
                        | OperationTimer
                        | Notes
                )
            ),
        }
    }
}

/// How many of the rows inside the fold this overlay has changed from All Overlays
fn fold_changed(s: &OverlaySettings, key: &str, shared: Shared) -> usize {
    let o = s.frame_overrides.get(key).cloned().unwrap_or_default();
    let a = appearance_for(s, key);
    [
        shared.font_color && o.text_color.is_some(),
        o.content_opacity.is_some(),
        o.element_radius.is_some(),
        o.bar_outline.is_some(),
        o.bar_outline_color.is_some(),
        o.bar_shine.is_some(),
        o.background_color.is_some(),
        o.corner_radius.is_some(),
        o.border_width.is_some(),
        o.border_color.is_some(),
        o.border_glow.is_some(),
        o.background_gradient.is_some(),
        o.font_family.is_some(),
        shared.metric && a.bar_gap.is_some(),
        shared.metric && o.bar_track.is_some(),
        shared.list_rows && a.overrides.show_empty_bars.is_some(),
    ]
    .into_iter()
    .filter(|changed| *changed)
    .count()
}

/// `top`, `show` and `look` are the tab's own rows for the three groups. In `look`
/// a tab lists its own Dynamic Background first: it follows Background Opacity
#[component]
pub(super) fn Page(
    draft: SettingsDraft,
    tab_key: Signal<String>,
    on_open_global: EventHandler<()>,
    top: Option<Element>,
    show: Option<Element>,
    look: Option<Element>,
) -> Element {
    let s = draft.current();
    let key = tab_key();
    let shared = Shared::of(&key);
    let has_top = top.is_some() || shared.font_scale || shared.list_rows || s.list_scale(&key).is_some();
    let changed = fold_changed(&s, &key, shared);
    let nav = use_context::<StyleNav>();

    rsx! {
        div { class: "settings-section",
            if has_top {
                div { class: "settings-group",
                    ScaleRow { draft, tab_key }
                    if shared.font_scale {
                        FrameOverrideRow { draft, tab_key, row: FrameRow::FontScale }
                    }
                    {top}
                    if shared.list_rows {
                        MetricOverrideRow { draft, tab_key, row: MetricRow::StackFromBottom }
                    }
                }
            }
            if show.is_some() || shared.metric {
                Section { group: Group::Show,
                    {show}
                    if shared.metric {
                        MetricOverrideRow { draft, tab_key, row: MetricRow::IconType }
                    }
                }
            }
            Section { group: Group::Look,
                FrameOverrideRow { draft, tab_key, row: FrameRow::Opacity }
                if shared.metric {
                    MetricOverrideRow { draft, tab_key, row: MetricRow::DynamicBackground }
                }
                {look}
                details { class: "collapsible",
                    summary { class: "collapsible-summary",
                        "More Style"
                        if changed > 0 {
                            span { class: "settings-check-note", "{changed} changed" }
                        }
                    }
                    if shared.font_color {
                        TextColorRow { draft, overlay: key.clone() }
                    }
                    FrameOverrideRow { draft, tab_key, row: FrameRow::ContentOpacity }
                    FrameOverrideRow { draft, tab_key, row: FrameRow::BarRadius }
                    if shared.metric {
                        MetricOverrideRow { draft, tab_key, row: MetricRow::Spacing }
                        FrameOverrideRow { draft, tab_key, row: FrameRow::BarTrack }
                        if shared.list_rows {
                            MetricOverrideRow { draft, tab_key, row: MetricRow::ShowEmptyBars }
                        }
                    }
                    FrameOverrideRow { draft, tab_key, row: FrameRow::Shine }
                    FrameOverrideRow { draft, tab_key, row: FrameRow::BarOutline }
                    FrameOverrideRow { draft, tab_key, row: FrameRow::BarOutlineColor }
                    for row in WINDOW_ROWS {
                        FrameOverrideRow { draft, tab_key, row }
                    }
                    FontOverrideRow { draft, tab_key }
                }
                p { class: "hint",
                    button { class: "link-btn", onclick: move |_| on_open_global.call(()),
                        "Change the Look of All Overlays "
                        i { class: "fa-solid fa-arrow-right" }
                    }
                    if shared.metric {
                        " · "
                        button { class: "link-btn", onclick: move |_| nav.open(ALL_METRICS_KEY),
                            "All Metrics "
                            i { class: "fa-solid fa-arrow-right" }
                        }
                    }
                }
            }
        }
    }
}
