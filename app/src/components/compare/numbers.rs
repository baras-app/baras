//! Numbers of the Compare pop-up: the metric, its tables and the change
//! between the pulls.

use std::collections::BTreeMap;

use dioxus::prelude::*;

use baras_types::formatting::{format_compact_f64, format_decimal_f64, format_duration_f32};
use baras_types::{CompareSideData, RaidOverviewRow, pair_players};

use super::Shared;
use super::crits::{crit_cells, crit_heads};
use super::metric::Metric;
use crate::components::PlayerName;
use crate::components::ability_icon::AbilityIcon;
use crate::components::class_icons::get_class_icon;
use crate::display::show_item_rating;

/// Abilities listed under Damage Taken by Ability
const TAKEN_ROWS: usize = 8;

pub(super) fn cell(v: Option<f64>, european: bool) -> String {
    v.map_or_else(|| "—".to_string(), |v| num(v, european))
}

pub(super) fn num(v: f64, european: bool) -> String {
    if v.abs() < 1000.0 {
        format_decimal_f64(v, 1, european)
    } else {
        format_compact_f64(v, european)
    }
}

/// The opened pull against the other (A − B): "+7.7%" (none when B is 0),
/// "+11.9K", and the class that colors them. None when even.
fn change_parts(
    a: f64,
    b: f64,
    lower_is_better: Option<bool>,
    european: bool,
) -> Option<(String, String, &'static str)> {
    let d = a - b;
    if d.abs() < 0.05 {
        return None;
    }
    let sign = if d > 0.0 { "+" } else { "−" };
    let pct = if b.abs() > f64::EPSILON {
        format!("{sign}{:.1}%", (d / b * 100.0).abs())
    } else {
        String::new()
    };
    // Colored only where one side is the better one
    let class = match lower_is_better {
        None => "",
        Some(lower) if (d < 0.0) == lower => "compare-better",
        Some(_) => "compare-worse",
    };
    Some((pct, format!("{sign}{}", num(d.abs(), european)), class))
}

/// The change cell between the two values: the percent, the amount on hover
pub(super) fn change_cell(a: Option<f64>, b: Option<f64>, lower_is_better: Option<bool>, european: bool) -> Element {
    let parts = a.zip(b).map(|(a, b)| change_parts(a, b, lower_is_better, european));
    match parts {
        None => rsx! { td { class: "compare-change" } },
        Some(None) => rsx! { td { class: "compare-change", "Even" } },
        Some(Some((pct, abs, class))) => {
            let shown = if pct.is_empty() { abs.clone() } else { pct };
            rsx! { td { class: "compare-change {class}", title: "{abs}", "{shown}" } }
        }
    }
}

/// The Change head's tooltip: which way the difference runs
pub(super) fn change_title(labels: &(String, String)) -> String {
    format!(
        "How {} differs from {}, in percent of {}. Hover a value for the amount",
        labels.0, labels.1, labels.1
    )
}

/// Column heads: what the rows are, each side by its label, the change between them
#[component]
pub(super) fn Head(
    first: &'static str,
    labels: (String, String),
    /// B's own name column, after its value
    #[props(default)]
    last: Option<&'static str>,
) -> Element {
    rsx! {
        thead {
            tr {
                th { "{first}" }
                th { class: "compare-num compare-A", span { class: "compare-swatch" } "{labels.0}" }
                th { class: "compare-change", title: change_title(&labels), "Change" }
                th { class: "compare-num compare-B", span { class: "compare-swatch" } "{labels.1}" }
                if let Some(last) = last {
                    th { "{last}" }
                }
            }
        }
    }
}

#[component]
pub(super) fn TakenTable(
    a: Shared<CompareSideData>,
    b: Shared<CompareSideData>,
    labels: (String, String),
    european: bool,
) -> Element {
    // Per second of each side's own window, so unequal windows compare fairly
    let secs = |d: &CompareSideData| d.window.map(|w| ((w.end - w.start) as f64).max(1.0));
    let (secs_a, secs_b) = (secs(&a), secs(&b));
    let mut by_ability: BTreeMap<i64, (String, f64, f64)> = BTreeMap::new();
    for r in &a.taken_by_ability {
        let e = by_ability
            .entry(r.ability_id)
            .or_insert_with(|| (r.ability_name.clone(), 0.0, 0.0));
        e.1 += r.total_value / secs_a.unwrap_or(1.0);
    }
    for r in &b.taken_by_ability {
        let e = by_ability
            .entry(r.ability_id)
            .or_insert_with(|| (r.ability_name.clone(), 0.0, 0.0));
        e.2 += r.total_value / secs_b.unwrap_or(1.0);
    }
    let mut rows: Vec<(i64, String, f64, f64)> = by_ability.into_iter().map(|(id, (n, x, y))| (id, n, x, y)).collect();
    rows.sort_by(|x, y| y.2.max(y.3).total_cmp(&x.2.max(x.3)));
    rows.truncate(TAKEN_ROWS);
    rsx! {
        div { class: "pull-history-table-wrap",
            table { class: "pull-history-table compare-table",
                Head { first: "Taken per Second by Ability", labels }
                tbody {
                    for (id, name, va, vb) in rows {
                        tr { key: "{id}",
                            td {
                                span { class: "compare-named",
                                    AbilityIcon { ability_id: id, size: 18 }
                                    span { class: "compare-name", title: "{name}", "{name}" }
                                }
                            }
                            td { class: "num", {cell(secs_a.map(|_| va), european)} }
                            {change_cell(secs_a.map(|_| va), secs_b.map(|_| vb), Some(true), european)}
                            td { class: "num", {cell(secs_b.map(|_| vb), european)} }
                        }
                    }
                }
            }
        }
    }
}

/// When `name` first died inside the side's window, so a low number reads as a death
/// (players, deaths of players inside the window) of one side
fn headcount(d: &CompareSideData) -> (usize, usize) {
    let players: Vec<&str> = d
        .players
        .iter()
        .filter(|r| r.entity_type == "Player")
        .map(|r| r.name.as_str())
        .collect();
    let deaths = d.window.map_or(0, |w| {
        d.deaths
            .iter()
            .filter(|x| players.contains(&x.name.as_str()) && (w.start..=w.end).contains(&x.death_time_secs))
            .count()
    });
    (players.len(), deaths)
}

/// "8" when both sides agree, else "8 / 7"
fn both(a: usize, b: usize) -> String {
    if a == b { a.to_string() } else { format!("{a} / {b}") }
}

fn died_at(d: &CompareSideData, name: &str) -> Option<f32> {
    let w = d.window?;
    d.deaths
        .iter()
        .find(|x| x.name == name && x.death_time_secs >= w.start && x.death_time_secs <= w.end)
        .map(|x| x.death_time_secs)
}

/// A skull in a side's color when that player died inside that side's window
fn death_mark(d: &CompareSideData, r: Option<&RaidOverviewRow>, letter: &'static str, label: &str) -> Element {
    let Some(t) = r.and_then(|r| died_at(d, &r.name)) else {
        return rsx! {};
    };
    rsx! {
        i { class: "fa-solid fa-skull compare-died compare-{letter}", title: "Died at {format_duration_f32(t)} in {label}" }
    }
}

/// Who recorded the pull: the player whose name is one of `loggers`
pub(super) fn logger_mark(r: Option<&RaidOverviewRow>, loggers: &[&String]) -> Element {
    if !r.is_some_and(|r| loggers.contains(&&r.name)) {
        return rsx! {};
    }
    rsx! {
        i { class: "fa-solid fa-user compare-logger", title: "Logged this pull" }
    }
}

/// `r`'s item rating logged at the start of side `d`'s pull
pub(super) fn rating_of(d: &CompareSideData, r: Option<&RaidOverviewRow>) -> Option<u16> {
    d.item_ratings.get(&r?.name).copied()
}

/// Discipline icon, name and item rating; the discipline's name is the icon's
/// tooltip. `ratings` are the A and B pulls' when one name stands for both
/// (shown as "(343 / 350)" when they differ), else the one side's and `None`.
pub(super) fn player_cell(r: Option<&RaidOverviewRow>, ratings: (Option<u16>, Option<u16>)) -> Element {
    player_cell_with(r, ratings, rsx! {})
}

/// `player_cell` with marks after the name
pub(super) fn player_cell_with(
    r: Option<&RaidOverviewRow>,
    ratings: (Option<u16>, Option<u16>),
    marks: Element,
) -> Element {
    let Some(r) = r else { return rsx! {} };
    let icon = r.class_icon.as_deref().and_then(get_class_icon);
    let (rating, differ) = match ratings {
        (Some(a), Some(b)) if a != b => (None, show_item_rating().then_some((a, b))),
        (a, b) => (a.or(b), None),
    };
    rsx! {
        span { class: "compare-named",
            if let Some(asset) = icon {
                img {
                    class: "class-icon",
                    src: *asset,
                    title: "{r.discipline_name.as_deref().unwrap_or(\"\")}",
                    alt: "",
                }
            }
            span { class: "compare-name", title: "{r.name}",
                PlayerName { name: r.name.clone(), rating }
                if let Some((a, b)) = differ {
                    span { class: "text-muted text-xs", " ({a} / {b})" }
                }
            }
            {marks}
        }
    }
}

#[component]
pub(super) fn PlayerTable(
    a: Shared<CompareSideData>,
    b: Shared<CompareSideData>,
    metric: Metric,
    labels: (String, String),
    /// Who recorded each pull
    loggers: (String, String),
    european: bool,
    on_focus: EventHandler<(String, String)>,
) -> Element {
    // One row per pair: the same player, else the same discipline, else the same role
    let mut rows: Vec<(Option<&RaidOverviewRow>, Option<&RaidOverviewRow>)> =
        pair_players(&a.players, &b.players, |r| metric.of(r))
            .into_iter()
            .map(|(i, j, _)| (i.map(|i| &a.players[i]), j.map(|j| &b.players[j])))
            .collect();
    let value = |r: Option<&RaidOverviewRow>| r.map(|r| metric.of(r));
    // Highest first, like a meter; players on one side only go last
    rows.sort_by(|x, y| {
        let paired = |r: &(Option<&RaidOverviewRow>, Option<&RaidOverviewRow>)| r.0.is_some() && r.1.is_some();
        let top = |r: &(Option<&RaidOverviewRow>, Option<&RaidOverviewRow>)| value(r.0).or(value(r.1)).unwrap_or(0.0);
        paired(y).cmp(&paired(x)).then(top(y).total_cmp(&top(x)))
    });
    // A second name column only when some row is not the same player twice
    let mixed = rows.iter().any(|(x, y)| x.map(|r| &r.name) != y.map(|r| &r.name));
    let lower = metric.lower_is_better();
    // The footer adds up the rows shown: players, no companions
    let total = |d: &CompareSideData| {
        d.window?;
        Some(
            d.players
                .iter()
                .filter(|r| r.entity_type == "Player")
                .map(|r| metric.of(r))
                .sum::<f64>(),
        )
    };
    let (total_a, total_b) = (total(&a), total(&b));
    let (count_a, count_b) = (headcount(&a), headcount(&b));
    // The players' own crits, where the metric has them
    let crits = |r: Option<&RaidOverviewRow>| r.and_then(|r| metric.crits(r));
    let has_crits = metric.crits(&RaidOverviewRow::default()).is_some();
    let foot_span = 1 + usize::from(mixed) + if has_crits { 4 } else { 0 };
    rsx! {
        div { class: "pull-history-table-wrap",
            table { class: "pull-history-table compare-table",
                thead {
                    tr {
                        th { "Player" }
                        th { class: "compare-num compare-A", span { class: "compare-swatch" } "{labels.0}" }
                        th { class: "compare-change", title: change_title(&labels), "Change" }
                        th { class: "compare-num compare-B", span { class: "compare-swatch" } "{labels.1}" }
                        if mixed {
                            th { "Player" }
                        }
                        if has_crits {
                            {crit_heads(&labels)}
                        }
                        th { class: "compare-drill-col" }
                    }
                }
                tbody {
                    for (i, (x, y)) in rows.iter().enumerate() {
                        tr {
                            key: "{i}",
                            // A paired row opens the two players against each other
                            class: if x.is_some() && y.is_some() { "compare-open" },
                            // The players who logged the pulls stand out
                            class: if x.is_some_and(|r| r.name == loggers.0) || y.is_some_and(|r| r.name == loggers.1) { "compare-focus-row" },
                            title: if x.is_some() && y.is_some() { "Compare these two players" },
                            onclick: {
                                let pair = x.zip(*y).map(|(x, y)| (x.name.clone(), y.name.clone()));
                                move |_| {
                                    if let Some(pair) = pair.clone() {
                                        on_focus.call(pair);
                                    }
                                }
                            },
                            // One name for both pulls carries both skulls
                            td {
                                {player_cell_with(*x, if mixed { (rating_of(&a, *x), None) } else { (rating_of(&a, *x), rating_of(&b, *y)) }, rsx! {
                                    {logger_mark(*x, &if mixed { vec![&loggers.0] } else { vec![&loggers.0, &loggers.1] })}
                                    {death_mark(&a, *x, "A", &labels.0)}
                                    if !mixed {
                                        {death_mark(&b, *y, "B", &labels.1)}
                                    }
                                })}
                            }
                            td { class: "num", {cell(value(*x), european)} }
                            {change_cell(value(*x), value(*y), lower, european)}
                            td { class: "num", {cell(value(*y), european)} }
                            if mixed {
                                td {
                                    {player_cell_with(*y, (rating_of(&b, *y), None), rsx! {
                                        {logger_mark(*y, &[&loggers.1])}
                                        {death_mark(&b, *y, "B", &labels.1)}
                                    })}
                                }
                            }
                            if has_crits {
                                {crit_cells(crits(*x), crits(*y))}
                            }
                            td { class: "compare-drill-col",
                                // Kept but hidden on one-sided rows, so the column keeps its width
                                i { class: if x.is_some() && y.is_some() { "fa-solid fa-chevron-right compare-drill" } else { "fa-solid fa-chevron-right compare-drill compare-drill-off" } }
                            }
                        }
                    }
                }
                tfoot {
                    tr { class: "compare-total",
                        td { title: "{labels.0} / {labels.1}",
                            "Raid"
                            span { class: "text-muted", " · {both(count_a.0, count_b.0)} Players · {both(count_a.1, count_b.1)} Deaths" }
                        }
                        td { class: "num", {cell(total_a, european)} }
                        {change_cell(total_a, total_b, lower, european)}
                        td { class: "num", {cell(total_b, european)} }
                        // One cell under the second name, the crits and the chevron, never a
                        // twin of the head's conditional cells
                        td { colspan: "{foot_span}" }
                    }
                }
            }
        }
    }
}
