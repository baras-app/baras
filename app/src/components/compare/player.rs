//! Player view of the Compare pop-up: one player of each pull. Their
//! rotations, their abilities, then their line over time.

use std::collections::BTreeMap;

use dioxus::prelude::*;

use baras_types::{AbilityBreakdown, CompareCut, ComparePlayerSide, CompareSide, CompareSideData, TimeSeriesPoint};

use super::Shown;
use super::numbers::{LineChart, Metric, cell, change_opt};
use super::timeline::Rotation;
use crate::api;
use crate::components::ability_icon::AbilityIcon;

fn window_of(d: &CompareSideData) -> (f32, f32) {
    d.window.map_or((0.0, 0.0), |w| (w.start, w.end - w.start))
}

fn line(d: &ComparePlayerSide, metric: Metric) -> Vec<TimeSeriesPoint> {
    match metric {
        Metric::Damage => d.damage.clone(),
        Metric::Healing => d.healing.clone(),
        Metric::Taken => d.taken.clone(),
    }
}

fn abilities(d: &ComparePlayerSide, metric: Metric) -> &[AbilityBreakdown] {
    match metric {
        Metric::Damage => &d.damage_abilities,
        Metric::Healing => &d.healing_abilities,
        Metric::Taken => &d.taken_abilities,
    }
}

#[component]
pub(super) fn PlayerView(
    sa: CompareSide,
    sb: CompareSide,
    cut: CompareCut,
    player_a: String,
    player_b: String,
    a: Shown,
    b: Shown,
    metric: Metric,
    labels: (String, String),
    european: bool,
) -> Element {
    // Props are plain values and the resource keeps its first closure, so it
    // reads them through a memo
    let args = use_memo(use_reactive!(|(sa, sb, cut, player_a, player_b)| (
        sa, sb, cut, player_a, player_b
    )));
    let data = use_resource(move || {
        let (sa, sb, cut, pa, pb) = args();
        async move { api::compare_players(&sa, &sb, &cut, &pa, &pb).await }
    });
    let ((start_a, len_a), (start_b, len_b)) = (window_of(&a.data), window_of(&b.data));
    match &*data.read() {
        None => rsx! { div { class: "empty-state-guidance text-muted", "Loading..." } },
        Some(Err(e)) => rsx! { p { class: "hint hint-warning", "{e}" } },
        Some(Ok(d)) => rsx! {
            h4 { class: "compare-section", "Rotation" }
            Rotation { a: d.a.casts.clone(), b: d.b.casts.clone(), start_a, len_a, start_b, len_b }
            h4 { class: "compare-section", "Abilities" }
            AbilityTable { a: d.a.clone(), b: d.b.clone(), len_a, len_b, metric, labels: labels.clone(), european }
            h4 { class: "compare-section", "{metric.label()} Over Time" }
            LineChart {
                a: line(&d.a, metric),
                b: line(&d.b, metric),
                start_a: start_a as f64,
                start_b: start_b as f64,
                label: metric.unit(),
                names: labels.clone(),
                european,
            }
        },
    }
}

/// One ability on both sides: per second, and presses
#[derive(Default)]
struct AbilityRow {
    name: String,
    a: f64,
    b: f64,
    casts_a: i64,
    casts_b: i64,
}

#[component]
fn AbilityTable(
    a: ComparePlayerSide,
    b: ComparePlayerSide,
    len_a: f32,
    len_b: f32,
    metric: Metric,
    labels: (String, String),
    european: bool,
) -> Element {
    // Effective healing, so overheal never counts
    let amount = |r: &AbilityBreakdown| {
        if metric == Metric::Healing {
            r.effective_total
        } else {
            r.total_value
        }
    };
    let mut by_id: BTreeMap<i64, AbilityRow> = BTreeMap::new();
    for r in abilities(&a, metric) {
        let e = by_id.entry(r.ability_id).or_default();
        e.name = r.ability_name.clone();
        e.a += amount(r) / (len_a as f64).max(1.0);
        e.casts_a += r.activation_count;
    }
    for r in abilities(&b, metric) {
        let e = by_id.entry(r.ability_id).or_default();
        e.name = r.ability_name.clone();
        e.b += amount(r) / (len_b as f64).max(1.0);
        e.casts_b += r.activation_count;
    }
    let mut rows: Vec<(i64, AbilityRow)> = by_id.into_iter().filter(|(_, r)| r.a > 0.0 || r.b > 0.0).collect();
    rows.sort_by(|x, y| y.1.a.max(y.1.b).total_cmp(&x.1.a.max(x.1.b)));
    let (has_a, has_b) = (len_a > 0.0, len_b > 0.0);
    let side = |on: bool, v: f64| on.then_some(v);
    let (total_a, total_b) = (
        side(has_a, rows.iter().map(|(_, r)| r.a).sum()),
        side(has_b, rows.iter().map(|(_, r)| r.b).sum()),
    );
    let lower = metric == Metric::Taken;
    // Presses belong to the player's own abilities, not to what hit them
    let casts = metric != Metric::Taken;
    rsx! {
        div { class: "pull-history-table-wrap",
            table { class: "pull-history-table compare-table",
                thead {
                    tr {
                        th { "Ability" }
                        th { class: "compare-num", "{labels.0}" }
                        th { class: "compare-num", "{labels.1}" }
                        th { class: "compare-num", "Change" }
                        if casts {
                            th { class: "compare-num", "Casts" }
                        }
                    }
                }
                tbody {
                    for (id, r) in rows.iter() {
                        tr { key: "{id}",
                            td {
                                span { class: "compare-named",
                                    AbilityIcon { ability_id: *id, size: 18 }
                                    span { class: "compare-name", title: "{r.name}", "{r.name}" }
                                }
                            }
                            td { class: "num", {cell(side(has_a, r.a), european)} }
                            td { class: "num", {cell(side(has_b, r.b), european)} }
                            td { class: "num {change_opt(side(has_a, r.a), side(has_b, r.b), lower, european).1}",
                                {change_opt(side(has_a, r.a), side(has_b, r.b), lower, european).0}
                            }
                            if casts {
                                td { class: "num", "{r.casts_a} → {r.casts_b}" }
                            }
                        }
                    }
                }
                tfoot {
                    tr { class: "compare-total",
                        td { "Total" }
                        td { class: "num", {cell(total_a, european)} }
                        td { class: "num", {cell(total_b, european)} }
                        td { class: "num {change_opt(total_a, total_b, lower, european).1}", {change_opt(total_a, total_b, lower, european).0} }
                        if casts {
                            td {}
                        }
                    }
                }
            }
        }
    }
}
