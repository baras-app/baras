//! The page of an overlay tab laid out by purpose: one card read in the order
//! an overlay is set up (size and layout, what it shows, how it looks). A tab
//! supplies only its own rows; the rows shared with the Global tab are placed
//! here, so they are the same on every page.

use baras_types::OverlayType;
use dioxus::prelude::*;

use crate::types::OverlaySettings;

use super::draft::{SettingsDraft, appearance_for};
use super::frame_style::{FontOverrideRow, FrameOverrideRow, FrameRow, ScaleRow, TextColorRow, WINDOW_ROWS};
use super::metrics_global::{MetricOverrideRow, MetricRow};
use super::widgets::{Group, Section};

/// Tabs built on `Page`; the shell draws their reset row and no separate overrides block
pub(super) fn is_by_purpose(key: &str) -> bool {
    matches!(
        OverlayType::from_config_key(key),
        Some(OverlayType::Metric(_) | OverlayType::EffectsA | OverlayType::EffectsB | OverlayType::EffectsC)
    )
}

/// How many of the rows inside the fold this overlay has changed from Global
fn fold_changed(s: &OverlaySettings, key: &str, is_metric: bool) -> usize {
    let o = s.frame_overrides.get(key).cloned().unwrap_or_default();
    let frame = [
        o.content_opacity.is_some(),
        o.bar_outline.is_some(),
        o.background_color.is_some(),
        o.corner_radius.is_some(),
        o.border_width.is_some(),
        o.border_color.is_some(),
        o.border_glow.is_some(),
        o.background_gradient.is_some(),
        o.font_family.is_some(),
    ];
    let a = appearance_for(s, key);
    let own = if is_metric {
        vec![
            o.text_color.is_some(),
            a.bar_gradient && a.overrides.gradient_intensity.is_some(),
            a.bar_radius.is_some(),
            a.bar_gap.is_some(),
            a.overrides.show_background_bar.is_some(),
            a.overrides.show_empty_bars.is_some(),
            a.overrides.class_icon_mode.is_some(),
        ]
    } else {
        vec![o.element_radius.is_some()]
    };
    frame.into_iter().chain(own).filter(|changed| *changed).count()
}

/// `top`, `show` and `look` are the tab's own rows for the three groups;
/// `look_after` are its own rows that follow Background Opacity
#[component]
pub(super) fn Page(
    draft: SettingsDraft,
    tab_key: Signal<String>,
    on_open_global: EventHandler<()>,
    top: Option<Element>,
    show: Option<Element>,
    look: Option<Element>,
    look_after: Option<Element>,
) -> Element {
    let s = draft.current();
    let key = tab_key();
    let kind = OverlayType::from_config_key(&key);
    let is_metric = matches!(kind, Some(OverlayType::Metric(_)));
    let has_font_scale = kind.is_some_and(|kind| kind.has_font_scale());
    let has_top = top.is_some() || has_font_scale || is_metric || s.list_scale(&key).is_some();
    let changed = fold_changed(&s, &key, is_metric);

    rsx! {
        div { class: "settings-section",
            if has_top {
                div { class: "settings-group",
                    ScaleRow { draft, tab_key }
                    if has_font_scale {
                        FrameOverrideRow { draft, tab_key, row: FrameRow::FontScale }
                    }
                    {top}
                    if is_metric {
                        MetricOverrideRow { draft, tab_key, row: MetricRow::StackFromBottom }
                    }
                }
            }
            if show.is_some() {
                Section { group: Group::Show, {show} }
            }
            Section { group: Group::Look,
                {look}
                FrameOverrideRow { draft, tab_key, row: FrameRow::Opacity }
                if is_metric {
                    MetricOverrideRow { draft, tab_key, row: MetricRow::DynamicBackground }
                }
                {look_after}
                details { class: "collapsible",
                    summary { class: "collapsible-summary",
                        "More Style for This Overlay Only"
                        if changed > 0 {
                            span { class: "settings-check-note", "{changed} changed" }
                        }
                    }
                    if is_metric {
                        TextColorRow { draft, overlay: key.clone() }
                    }
                    FrameOverrideRow { draft, tab_key, row: FrameRow::ContentOpacity }
                    if is_metric {
                        if appearance_for(&s, &key).bar_gradient {
                            MetricOverrideRow { draft, tab_key, row: MetricRow::Gradient }
                        }
                        MetricOverrideRow { draft, tab_key, row: MetricRow::Radius }
                        MetricOverrideRow { draft, tab_key, row: MetricRow::Spacing }
                        MetricOverrideRow { draft, tab_key, row: MetricRow::BackgroundBar }
                        MetricOverrideRow { draft, tab_key, row: MetricRow::ShowEmptyBars }
                        MetricOverrideRow { draft, tab_key, row: MetricRow::IconType }
                    } else {
                        FrameOverrideRow { draft, tab_key, row: FrameRow::ElementRadius }
                    }
                    FrameOverrideRow { draft, tab_key, row: FrameRow::BarOutline }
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
                }
            }
        }
    }
}
