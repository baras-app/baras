//! Player view of the Compare pop-up: one player of each pull. Their
//! rotations, their abilities, then their line over time.

use std::collections::BTreeMap;

use dioxus::prelude::*;

use baras_types::formatting::format_duration_f32;
use baras_types::{AbilityBreakdown, CompareCut, ComparePlayerSide, CompareSide, CompareSideData, RaidOverviewRow};

use super::charts::OverTime;
use super::crits::{CritSums, crit_cells, crit_heads};
use super::deaths::Deaths;
use super::metric::{Metric, MetricTitle};
use super::numbers::{cell, change_cell, change_title, player_cell, rating_of};
use super::rotation::Rotation;
use super::{Card, Shown};
use crate::api;
use crate::components::ability_icon::AbilityIcon;
use crate::components::mirror_names::{display_id, display_name, pair_id};

fn window_of(d: &CompareSideData) -> (f32, f32) {
    d.window.map_or((0.0, 0.0), |w| (w.start, w.end - w.start))
}

/// The metric's abilities; none where the log has no per-ability split of it
fn abilities(d: &ComparePlayerSide, metric: Metric) -> Option<&[AbilityBreakdown]> {
    Some(match metric {
        Metric::Damage => &d.damage_abilities,
        Metric::Healing => &d.healing_abilities,
        Metric::HealingTaken => &d.healing_taken_abilities,
        Metric::Taken => &d.taken_abilities,
        Metric::BossDamage | Metric::Threat | Metric::Apm => return None,
    })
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
    metric: Signal<Metric>,
    labels: (String, String),
    european: bool,
    at: Signal<f32>,
    #[props(default)] is_dummy: bool,
) -> Element {
    let row_a = a.data.players.iter().find(|r| r.name == player_a).cloned();
    let row_b = b.data.players.iter().find(|r| r.name == player_b).cloned();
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
    // Picked in the abilities' title
    let metric_pick = metric;
    let metric = metric_pick();
    match &*data.read() {
        None => rsx! { div { class: "empty-state-guidance text-muted", "Loading..." } },
        Some(Err(e)) => rsx! { p { class: "hint hint-warning", "{e}" } },
        Some(Ok(d)) => rsx! {
            // Who this view is about, beside the data rather than only in the pickers;
            // a dummy parse is one character against themselves
            if !is_dummy {
                Card {
                    div { class: "compare-pair",
                        {pair_side("A", row_a.as_ref(), rating_of(&a.data, row_a.as_ref()))}
                        span { class: "text-muted", "vs" }
                        {pair_side("B", row_b.as_ref(), rating_of(&b.data, row_b.as_ref()))}
                    }
                }
            }
            // Titled by the rotation itself, beside its time controls
            Card {
                Rotation { a: d.a.casts.clone(), b: d.b.casts.clone(), start_a, start_b, len: len_a.max(len_b), at }
            }
            // Always shown: its title is where the metric is picked
            Card {
                MetricTitle { prefix: "Abilities by", metric: metric_pick }
                if abilities(&d.a, metric).is_some() {
                    AbilityTable { a: d.a.clone(), b: d.b.clone(), len_a, len_b, metric, labels: labels.clone(), european }
                } else {
                    div { class: "empty-state-guidance text-muted", "No Ability Breakdown for {metric.label()}" }
                }
            }
            if let (Some(la), Some(lb)) = (metric.line(&d.a.lines), metric.line(&d.b.lines)) {
                Card { title: "{metric.label()} Over Time",
                    OverTime {
                        a: la.to_vec(),
                        b: lb.to_vec(),
                        start_a: start_a as f64,
                        start_b: start_b as f64,
                        metric,
                        names: labels.clone(),
                        european,
                        jump: at,
                        burst: true,
                    }
                }
            }
            // Who else died around them, in the same order as the raid view's
            Deaths { a: a.clone(), b: b.clone(), labels: labels.clone() }
        },
    }
}

/// One compared player: their side's color, icon, name and discipline
fn pair_side(letter: &str, r: Option<&RaidOverviewRow>, rating: Option<u16>) -> Element {
    rsx! {
        span { class: "compare-pair-side compare-{letter}",
            span { class: "compare-swatch" }
            {player_cell(r, (rating, None))}
            if let Some(d) = r.and_then(|r| r.discipline_name.as_deref()) {
                span { class: "text-muted", "{d}" }
            }
        }
    }
}

/// One ability on both sides: total, per second, presses and crits. `id` and `name` are
/// as first logged; mirror abilities share a row.
#[derive(Default)]
struct AbilityRow {
    id: i64,
    name: String,
    a: f64,
    b: f64,
    total_a: f64,
    total_b: f64,
    casts_a: i64,
    casts_b: i64,
    crits_a: CritSums,
    crits_b: CritSums,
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
        if matches!(metric, Metric::Healing | Metric::HealingTaken) {
            r.effective_total
        } else {
            r.total_value
        }
    };
    let mut by_id: BTreeMap<i64, AbilityRow> = BTreeMap::new();
    for r in abilities(&a, metric).unwrap_or_default() {
        let e = by_id.entry(pair_id(r.ability_id)).or_default();
        if e.name.is_empty() {
            (e.id, e.name) = (r.ability_id, r.ability_name.clone());
        }
        e.a += amount(r) / (len_a as f64).max(1.0);
        e.total_a += amount(r);
        e.casts_a += r.activation_count;
        e.crits_a.add(r, amount(r));
    }
    for r in abilities(&b, metric).unwrap_or_default() {
        let e = by_id.entry(pair_id(r.ability_id)).or_default();
        if e.name.is_empty() {
            (e.id, e.name) = (r.ability_id, r.ability_name.clone());
        }
        e.b += amount(r) / (len_b as f64).max(1.0);
        e.total_b += amount(r);
        e.casts_b += r.activation_count;
        e.crits_b.add(r, amount(r));
    }
    let mut rows: Vec<(i64, AbilityRow)> = by_id.into_iter().filter(|(_, r)| r.a > 0.0 || r.b > 0.0).collect();
    rows.sort_by(|x, y| y.1.a.max(y.1.b).total_cmp(&x.1.a.max(x.1.b)));
    let (has_a, has_b) = (len_a > 0.0, len_b > 0.0);
    let side = |on: bool, v: f64| on.then_some(v);
    let sum = |f: fn(&AbilityRow) -> f64| rows.iter().map(|(_, r)| f(r)).sum::<f64>();
    let (total_a, total_b) = (side(has_a, sum(|r| r.a)), side(has_b, sum(|r| r.b)));
    let (amount_a, amount_b) = (side(has_a, sum(|r| r.total_a)), side(has_b, sum(|r| r.total_b)));
    let (mut crits_a, mut crits_b) = (CritSums::default(), CritSums::default());
    for (_, r) in &rows {
        crits_a.merge(&r.crits_a);
        crits_b.merge(&r.crits_b);
    }
    let lower = metric.lower_is_better();
    // Presses and crits belong to the player's own abilities, not to what hit or healed them
    let own = matches!(metric, Metric::Damage | Metric::Healing);
    let pair = |a: Option<f64>, b: Option<f64>| format!("{} / {}", cell(a, european), cell(b, european));
    // Raw presses over windows of different lengths read as pressing less: per minute then
    let per_min = (len_a - len_b).abs() > 1.0;
    let lengths = format!("{} / {}", format_duration_f32(len_a), format_duration_f32(len_b));
    let count = |n: i64, len: f32| {
        if per_min {
            format!("{:.1}", n as f32 * 60.0 / len.max(1.0))
        } else {
            n.to_string()
        }
    };
    rsx! {
        div { class: "pull-history-table-wrap",
            table { class: "pull-history-table compare-table",
                thead {
                    tr {
                        th { "Ability" }
                        th { class: "compare-num", title: "Amount over {lengths}: {labels.0} / {labels.1}", "Total" }
                        th { class: "compare-num compare-A", span { class: "compare-swatch" } "{labels.0}" }
                        th { class: "compare-change", title: change_title(&labels), "Change" }
                        th { class: "compare-num compare-B", span { class: "compare-swatch" } "{labels.1}" }
                        if own {
                            if per_min {
                                th { class: "compare-num", title: "Presses per minute, as the windows run {lengths}: {labels.0} / {labels.1}", "Casts / Min" }
                            } else {
                                th { class: "compare-num", title: "Presses: {labels.0} / {labels.1}", "Casts" }
                            }
                            if per_min {
                                th { class: "compare-num", title: "Hits per minute, as the windows run {lengths}: {labels.0} / {labels.1}", "Hits / Min" }
                            } else {
                                th { class: "compare-num", title: "Hits landed: {labels.0} / {labels.1}", "Hits" }
                            }
                            th { class: "compare-num", title: "Mean amount of one hit: {labels.0} / {labels.1}", "Avg Hit" }
                            {crit_heads(&labels)}
                        }
                    }
                }
                tbody {
                    for (id, r) in rows.iter() {
                        tr { key: "{id}",
                            td {
                                span { class: "compare-named",
                                    AbilityIcon { ability_id: display_id(r.id), size: 18 }
                                    span { class: "compare-name", title: "{display_name(r.id, &r.name)}", "{display_name(r.id, &r.name)}" }
                                }
                            }
                            td { class: "num", "{pair(side(has_a, r.total_a), side(has_b, r.total_b))}" }
                            td { class: "num", {cell(side(has_a, r.a), european)} }
                            {change_cell(side(has_a, r.a), side(has_b, r.b), lower, european)}
                            td { class: "num", {cell(side(has_b, r.b), european)} }
                            if own {
                                td { class: "num", "{count(r.casts_a, len_a)} / {count(r.casts_b, len_b)}" }
                                td { class: "num", "{count(r.crits_a.hits(), len_a)} / {count(r.crits_b.hits(), len_b)}" }
                                td { class: "num", "{pair(r.crits_a.avg_hit(), r.crits_b.avg_hit())}" }
                                {crit_cells(r.crits_a.rates(), r.crits_b.rates())}
                            }
                        }
                    }
                }
                tfoot {
                    tr { class: "compare-total",
                        td { "Total" }
                        td { class: "num", "{pair(amount_a, amount_b)}" }
                        td { class: "num", {cell(total_a, european)} }
                        {change_cell(total_a, total_b, lower, european)}
                        td { class: "num", {cell(total_b, european)} }
                        // Same cells as the head's conditional ones, never a twin of them
                        if own {
                            td {}
                            td { class: "num", "{count(crits_a.hits(), len_a)} / {count(crits_b.hits(), len_b)}" }
                            td { class: "num", "{pair(crits_a.avg_hit(), crits_b.avg_hit())}" }
                            {crit_cells(crits_a.rates(), crits_b.rates())}
                        }
                    }
                }
            }
        }
    }
}
