//! Numbers of the Compare pop-up. One metric switch drives the raid line
//! and the player table; the raid summary sits under the line.

use std::collections::BTreeMap;

use dioxus::prelude::*;
use serde_json::{Value, json};

use baras_types::formatting::{format_compact_f64, format_decimal_f64};
use baras_types::{CompareSideData, RaidOverviewRow, TimeSeriesPoint, pair_players};

use crate::components::ability_icon::AbilityIcon;
use crate::components::class_icons::get_class_icon;
use crate::components::echarts::{
    dispose_chart, init_chart, json_to_js, next_animation_frame, set_js_fn, set_option_replace,
};
use crate::components::history::{axis_text, chart_tooltip, grid_lines, legend_text};
use crate::theme::ActiveTheme;
use crate::utils::css_var;

/// Abilities listed under Damage Taken by Ability
const TAKEN_ROWS: usize = 8;
const CHART_ID: &str = "compare-raid-line";
/// m:ss of a value in seconds
const CLOCK: &str = "var s = Math.floor(v % 60); return Math.floor(v / 60) + ':' + (s < 10 ? '0' : '') + s;";
/// Time into the window, then each pull's value
const TOOLTIP: &str = "var v = params[0].value[0], s = Math.floor(v % 60);\
    var out = '<div style=\"font-size:11px;opacity:.7;margin-bottom:2px\">' + Math.floor(v / 60) + ':' + (s < 10 ? '0' : '') + s + '</div>';\
    for (var i = 0; i < params.length; i++) {\
      out += '<div>' + params[i].marker + params[i].seriesName + ' <b>' + params[i].value[2] + '</b></div>';\
    }\
    return out;";

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Metric {
    Damage,
    Healing,
    Taken,
}

impl Metric {
    pub(super) const ALL: [Self; 3] = [Self::Damage, Self::Healing, Self::Taken];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Damage => "Damage",
            Self::Healing => "Healing",
            Self::Taken => "Damage Taken",
        }
    }

    /// Per-second unit of the metric
    pub(super) fn unit(self) -> &'static str {
        match self {
            Self::Damage => "DPS",
            Self::Healing => "HPS",
            Self::Taken => "DTPS",
        }
    }

    pub(super) fn of(self, r: &RaidOverviewRow) -> f64 {
        match self {
            Self::Damage => r.dps,
            Self::Healing => r.ehps,
            Self::Taken => r.dtps,
        }
    }

    pub(super) fn line(self, d: &CompareSideData) -> &[TimeSeriesPoint] {
        match self {
            Self::Damage => &d.raid_damage,
            Self::Healing => &d.raid_healing,
            Self::Taken => &d.raid_taken,
        }
    }

    pub(super) fn lower_is_better(self) -> bool {
        self == Self::Taken
    }
}

pub(super) fn cell(v: Option<f64>, european: bool) -> String {
    v.map_or_else(|| "—".to_string(), |v| num(v, european))
}

/// Change text and class when both sides have a value
pub(super) fn change_opt(
    a: Option<f64>,
    b: Option<f64>,
    lower_is_better: bool,
    european: bool,
) -> (String, &'static str) {
    match (a, b) {
        (Some(a), Some(b)) => change(a, b, lower_is_better, european),
        _ => (String::new(), ""),
    }
}

pub(super) fn num(v: f64, european: bool) -> String {
    if v.abs() < 1000.0 {
        format_decimal_f64(v, 1, european)
    } else {
        format_compact_f64(v, european)
    }
}

/// "+11.9K (+7.7%)" and the class that colors it
fn change(a: f64, b: f64, lower_is_better: bool, european: bool) -> (String, &'static str) {
    let d = b - a;
    if d.abs() < 0.05 {
        return ("Even".to_string(), "");
    }
    let sign = if d > 0.0 { "+" } else { "−" };
    let pct = if a.abs() > f64::EPSILON {
        format!(" ({sign}{:.1}%)", (d / a * 100.0).abs())
    } else {
        String::new()
    };
    let good = (d < 0.0) == lower_is_better;
    (
        format!("{sign}{}{pct}", num(d.abs(), european)),
        if good { "compare-better" } else { "compare-worse" },
    )
}

/// Column heads: what the rows are, then each side by its label
#[component]
fn Head(first: &'static str, labels: (String, String)) -> Element {
    rsx! {
        thead {
            tr {
                th { "{first}" }
                th { class: "compare-num", "{labels.0}" }
                th { class: "compare-num", "{labels.1}" }
                th { class: "compare-num", "Change" }
            }
        }
    }
}

/// One side's line: `[seconds into its window, per second, shown text]`
fn line_series(name: &str, points: &[TimeSeriesPoint], start: f64, color: &str, european: bool) -> Value {
    let data: Vec<Value> = points
        .iter()
        .map(|p| {
            json!([
                p.bucket_start_ms as f64 / 1000.0 - start,
                p.total_value,
                num(p.total_value, european)
            ])
        })
        .collect();
    json!({ "name": name, "type": "line", "data": data, "showSymbol": false, "color": color, "lineStyle": { "width": 1.5 } })
}

/// A against B per second over time; `start_*` is where each side's window begins
#[component]
pub(super) fn LineChart(
    a: Vec<TimeSeriesPoint>,
    b: Vec<TimeSeriesPoint>,
    start_a: f64,
    start_b: f64,
    label: &'static str,
    names: (String, String),
    european: bool,
) -> Element {
    // Props are plain values and the effect keeps its first closure, so it
    // reads them through a memo
    let data = use_memo(use_reactive!(|(a, b, start_a, start_b, label, names, european)| (
        a, b, start_a, start_b, label, names, european
    )));
    let active_theme = try_use_context::<ActiveTheme>();
    use_effect(move || {
        // Colors resolve from CSS when the option is built: rebuild on a theme flip
        if let Some(ActiveTheme(t)) = active_theme {
            t.read();
        }
        let (a, b, start_a, start_b, label, names, european) = data();
        spawn(async move {
            // The host exists after this render; two frames give it a size
            next_animation_frame().await;
            next_animation_frame().await;
            let option = json!({
                "animation": false,
                "grid": { "left": 56, "right": 16, "top": 34, "bottom": 24 },
                "legend": { "top": 4, "right": 10, "textStyle": legend_text() },
                "tooltip": chart_tooltip("axis"),
                "xAxis": { "type": "value", "min": 0, "max": "dataMax", "axisLabel": axis_text(), "splitLine": { "show": false } },
                "yAxis": {
                    "type": "value",
                    "name": label,
                    "nameLocation": "end",
                    "nameTextStyle": { "color": css_var("--text-primary"), "fontSize": 12, "fontWeight": 600, "align": "left" },
                    "axisLabel": axis_text(),
                    "splitLine": grid_lines(),
                },
                "series": [
                    line_series(&names.0, &a, start_a, &css_var("--series-1"), european),
                    line_series(&names.1, &b, start_b, &css_var("--series-2"), european),
                ],
            });
            if let (Some(chart), Some(js)) = (init_chart(CHART_ID), json_to_js(&option)) {
                set_js_fn(&js, &["tooltip", "formatter"], "params", TOOLTIP);
                set_js_fn(&js, &["xAxis", "axisLabel", "formatter"], "v", CLOCK);
                set_js_fn(
                    &js,
                    &["yAxis", "axisLabel", "formatter"],
                    "v",
                    "return v >= 1000 ? (v / 1000) + 'K' : v;",
                );
                set_option_replace(&chart, &js);
            }
        });
    });
    use_drop(|| dispose_chart(CHART_ID));
    rsx! {
        div { id: CHART_ID, class: "hist-chart-surface compare-chart" }
    }
}

#[component]
pub(super) fn TakenTable(a: CompareSideData, b: CompareSideData, labels: (String, String), european: bool) -> Element {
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
                            td { class: "num", {cell(secs_b.map(|_| vb), european)} }
                            td { class: "num {change_opt(secs_a.map(|_| va), secs_b.map(|_| vb), true, european).1}",
                                {change_opt(secs_a.map(|_| va), secs_b.map(|_| vb), true, european).0}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Discipline icon and name; the discipline's name is the icon's tooltip
pub(super) fn player_cell(r: Option<&RaidOverviewRow>) -> Element {
    let Some(r) = r else { return rsx! {} };
    let icon = r.class_icon.as_deref().and_then(get_class_icon);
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
            span { class: "compare-name", title: "{r.name}", "{r.name}" }
        }
    }
}

#[component]
pub(super) fn PlayerTable(
    a: CompareSideData,
    b: CompareSideData,
    metric: Metric,
    labels: (String, String),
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
    rsx! {
        div { class: "pull-history-table-wrap",
            table { class: "pull-history-table compare-table",
                thead {
                    tr {
                        th { "Player" }
                        th { class: "compare-num", "{labels.0}" }
                        th { class: "compare-num", "{labels.1}" }
                        if mixed {
                            th { "Player" }
                        }
                        th { class: "compare-num", "Change" }
                    }
                }
                tbody {
                    for (i, (x, y)) in rows.iter().enumerate() {
                        tr {
                            key: "{i}",
                            // A paired row opens the two players against each other
                            class: if x.is_some() && y.is_some() { "compare-open" },
                            title: if x.is_some() && y.is_some() { "Compare these two players" },
                            onclick: {
                                let pair = x.zip(*y).map(|(x, y)| (x.name.clone(), y.name.clone()));
                                move |_| {
                                    if let Some(pair) = pair.clone() {
                                        on_focus.call(pair);
                                    }
                                }
                            },
                            td { {player_cell(*x)} }
                            td { class: "num", {cell(value(*x), european)} }
                            td { class: "num", {cell(value(*y), european)} }
                            if mixed {
                                td { {player_cell(*y)} }
                            }
                            td { class: "num {change_opt(value(*x), value(*y), lower, european).1}",
                                {change_opt(value(*x), value(*y), lower, european).0}
                            }
                        }
                    }
                }
                tfoot {
                    tr { class: "compare-total",
                        td { "Raid" }
                        td { class: "num", {cell(total_a, european)} }
                        td { class: "num", {cell(total_b, european)} }
                        if mixed {
                            td {}
                        }
                        td { class: "num {change_opt(total_a, total_b, lower, european).1}", {change_opt(total_a, total_b, lower, european).0} }
                    }
                }
            }
        }
    }
}
