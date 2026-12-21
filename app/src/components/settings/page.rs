//! The page of every overlay tab: one card read in the order
//! an overlay is set up (size and layout, what it shows, how it looks). A tab
//! supplies only its own rows; the rows shared with All Overlays are placed
//! here, so they are the same on every page.

use baras_types::OverlayType;
use dioxus::prelude::*;

use crate::types::OverlaySettings;

use super::ALL_METRICS_KEY;
use super::draft::{SettingsDraft, appearance_for};
use super::frame_style::{FrameRow, ScaleRow, StyleRow, WINDOW_ROWS};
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
        let font_color = kind.is_some_and(|kind| match kind {
            Metric(_) | Challenges | TimersA | TimersB | DotTracker | AbilityCast | BossPriority | CombatTime
            | OperationTimer | Notes => true,
            Personal | PvpScorecard | Raid | BossHealth | Alerts | EffectsA | EffectsB | EffectsC | Cooldowns
            | CooldownsB | EnemyFrames => false,
        });
        Self {
            font_scale: kind.is_some_and(|kind| kind.has_font_scale()),
            metric: list_rows || kind == Some(Challenges),
            list_rows,
            font_color,
        }
    }
}

/// A row inside the "More Style" fold
#[derive(Clone, Copy, PartialEq)]
enum FoldRow {
    Frame(FrameRow),
    Metric(MetricRow),
}

/// The fold's rows in order: what it shows and what its "changed" count covers
fn fold_rows(shared: Shared) -> Vec<FoldRow> {
    use FoldRow::{Frame, Metric};
    let mut rows = Vec::new();
    if shared.font_color {
        rows.push(Frame(FrameRow::TextColor));
    }
    rows.extend([Frame(FrameRow::ContentOpacity), Frame(FrameRow::BarRadius)]);
    if shared.metric {
        rows.extend([Metric(MetricRow::Spacing), Frame(FrameRow::BarTrack)]);
    }
    if shared.list_rows {
        rows.push(Metric(MetricRow::ShowEmptyBars));
    }
    rows.extend([
        Frame(FrameRow::Shine),
        Frame(FrameRow::BarOutline),
        Frame(FrameRow::BarOutlineColor),
    ]);
    rows.extend(WINDOW_ROWS.map(Frame));
    rows.push(Frame(FrameRow::Font));
    rows
}

impl FoldRow {
    /// The overlay sets its own value instead of following All Overlays or All Metrics
    fn is_changed(self, s: &OverlaySettings, key: &str) -> bool {
        match self {
            Self::Frame(row) => s.frame_overrides.get(key).is_some_and(|o| row.is_set(o)),
            Self::Metric(row) => row.is_set(&appearance_for(s, key)),
        }
    }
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
    let fold = fold_rows(shared);
    let changed = fold.iter().filter(|row| row.is_changed(&s, &key)).count();
    let nav = use_context::<StyleNav>();

    rsx! {
        div { class: "settings-section",
            if has_top {
                div { class: "settings-group",
                    ScaleRow { draft, tab_key }
                    if shared.font_scale {
                        StyleRow { draft, tab_key, row: FrameRow::FontScale }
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
                StyleRow { draft, tab_key, row: FrameRow::Opacity }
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
                    for row in fold {
                        match row {
                            FoldRow::Frame(row) => rsx! { StyleRow { draft, tab_key, row } },
                            FoldRow::Metric(row) => rsx! { MetricOverrideRow { draft, tab_key, row } },
                        }
                    }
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
