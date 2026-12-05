//! Per-boss charts for the Overview: your DPS and EHPS on every pull, and
//! pulls per raid session. Options are built as JSON and applied through the
//! shared ECharts helpers; the rows come from the same resource as the
//! table, so the charts follow the selection and filters for free. Clicking
//! a point or bar publishes a `ChartPick` the table narrows itself to.

use crate::display::MONTHS;
use crate::theme::ActiveTheme;
use crate::utils::css_var;
use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use baras_types::formatting;
use baras_types::history::PullRow;

use crate::components::class_icons::{get_class_icon, get_role_icon};

use crate::components::echarts::{
    dispose_chart, escape, init_chart, json_to_js, next_animation_frame, on_column_click, set_js_fn, set_option_replace,
};

/// What a chart click selects. Carried on every data item as `pick`, so the
/// click handler only has to deserialize what ECharts hands back.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChartPick {
    Pull { filename: String, start_ms: i64 },
    Night { character: String, date: String },
}

impl ChartPick {
    pub fn matches(&self, row: &PullRow) -> bool {
        match self {
            ChartPick::Pull { filename, start_ms } => row.filename == *filename && row.start_ms == *start_ms,
            ChartPick::Night { character, date } => {
                let (c, d) = night_key(row);
                c == *character && d == *date
            }
        }
    }

    pub fn label(&self, rows: &[PullRow]) -> String {
        match self {
            ChartPick::Pull { .. } => rows
                .iter()
                .find(|r| self.matches(r))
                .map(|r| format!("pull {}", pull_label(&r.timestamp)))
                .unwrap_or_else(|| "pull".into()),
            ChartPick::Night { character, date } => format!("{character} · {date}"),
        }
    }
}

const DPS_ID: &str = "hist-chart-dps";
const EHPS_ID: &str = "hist-chart-ehps";
const NIGHTS_ID: &str = "hist-chart-nights";
const CHART_IDS: [&str; 3] = [DPS_ID, EHPS_ID, NIGHTS_ID];
/// Kill / wipe colours for the hover dot and the tooltip's result line
const KILL_COLOR: &str = "--color-success";
const WIPE_COLOR: &str = "--color-error";
const NO_KILL_COLOR: &str = "--text-disabled";

/// `Sep 12 19:15:03` from an ISO timestamp. Each pull gets its own category
/// (seconds keep same-minute pulls apart); the axis label formatter shows
/// only the day, the tooltip shows all of it.
fn pull_label(iso: &str) -> String {
    let month = iso
        .get(5..7)
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| MONTHS.get(m.wrapping_sub(1)));
    let day = iso.get(8..10).and_then(|d| d.parse::<u32>().ok());
    let time = crate::display::clock_iso(crate::display::clock_12h(), iso, true);
    match (month, day) {
        (Some(m), Some(d)) => format!("{m} {d} {time}"),
        _ => iso.to_string(),
    }
}

/// A pull point: its value plus what the tooltip shows (character with role
/// and discipline icons, the value as text, kill or wipe) and the click pick
fn pull_point(r: &PullRow, value: i64, shown: String) -> Value {
    let icon = |a: Option<&'static manganis::Asset>| a.map(|a| a.to_string()).unwrap_or_default();
    let (result, result_color) = match r.boss_hp_pct {
        _ if r.success => ("Kill".to_string(), KILL_COLOR),
        Some(pct) => (format!("Wipe · {pct:.1} %"), WIPE_COLOR),
        None => ("Wipe".to_string(), WIPE_COLOR),
    };
    let result_color = css_var(result_color);
    json!({
        "value": value,
        "pick": ChartPick::Pull { filename: r.filename.clone(), start_ms: r.start_ms },
        "when": pull_label(&r.timestamp),
        // Invisible until hovered (the series' emphasis), but still a click target
        "itemStyle": { "color": result_color, "opacity": 0 },
        "who": escape(&r.character),
        "role": icon(r.role_icon.as_deref().and_then(get_role_icon)),
        "disc": icon(r.discipline_icon.as_deref().and_then(get_class_icon)),
        "shown": shown,
        "result": result,
        "rc": result_color,
    })
}

/// Tooltip body for pull charts (axis trigger); reads the `pull_point` fields.
/// Role lines count their own pulls, so a column can hold one pull per role:
/// each gets its own block.
const PULL_TOOLTIP: &str = "var img = function (u) { return u ? '<img src=\"' + u + '\" style=\"width:16px;height:16px;vertical-align:-3px;margin-right:4px\">' : ''; };\
    return params.filter(function (x) { return x.data && x.data.who; }).map(function (p) { var d = p.data;\
      return '<div style=\"font-size:11px;opacity:.7;margin-bottom:2px\">' + d.when + '</div>'\
        + '<div>' + img(d.role) + img(d.disc) + '<b>' + d.who + '</b></div>'\
        + '<div>' + p.marker + p.seriesName + ': <b>' + (d.shown || p.value) + '</b></div>'\
        + '<div style=\"color:' + d.rc + ';font-weight:600\">' + (d.result || '') + '</div>';\
    }).join('<div style=\"height:6px\"></div>');";

// ─── Shared look of every history chart (boss, dummy, PvP) ───────────────

/// Title top left, the same on every chart
pub(super) fn chart_title(text: &str) -> Value {
    json!({ "text": text, "left": 8, "top": 6, "textStyle": { "color": css_var("--text-primary"), "fontSize": 12, "fontWeight": 600 } })
}

/// Tooltip box; `trigger` is "axis" or "item"
pub(super) fn chart_tooltip(trigger: &str) -> Value {
    json!({ "trigger": trigger, "backgroundColor": css_var("--bg-elevated"), "borderColor": css_var("--border-strong"), "textStyle": { "color": css_var("--text-primary") } })
}

/// Axis tick labels and axis names
pub(super) fn axis_text() -> Value {
    json!({ "color": css_var("--text-muted"), "fontSize": 10 })
}

/// Gridlines across the plot
pub(super) fn grid_lines() -> Value {
    json!({ "lineStyle": { "color": css_var("--border-subtle") } })
}

/// Legend text
pub(super) fn legend_text() -> Value {
    json!({ "color": css_var("--text-secondary"), "fontSize": 10 })
}

/// Value axis with the shared labels and gridlines
fn value_axis() -> Value {
    json!({ "type": "value", "axisLabel": axis_text(), "splitLine": grid_lines() })
}

fn base_option(title: &str) -> Value {
    json!({
        "title": chart_title(title),
        "grid": { "left": 52, "right": 16, "top": 34, "bottom": 28 },
        "animation": false,
        "tooltip": chart_tooltip("axis"),
        "axisPointer": { "triggerEmphasis": false },
    })
}

/// Pulls evenly spaced in order, labelled by day; ECharts thins the labels
/// to what fits, and the tooltip carries the full time.
fn pull_axis(labels: Vec<String>) -> Value {
    json!({
        "type": "category",
        "data": labels,
        "axisLabel": { "color": css_var("--text-muted"), "fontSize": 10, "hideOverlap": true },
        "axisTick": { "alignWithLabel": true },
        "splitLine": { "show": false }
    })
}

/// Axis labels at period boundaries only, keyed by point index: months
/// while they fit, then quarters, then years. The points themselves stay
/// evenly spaced and unlabelled; the tooltip has their time.
pub(super) fn period_ticks(timestamps: &[&str]) -> Value {
    let ym = |ts: &str| -> Option<(u32, u32)> { Some((ts.get(..4)?.parse().ok()?, ts.get(5..7)?.parse().ok()?)) };
    let month = |(y, m): (u32, u32)| format!("{} {y}", MONTHS[(m as usize).saturating_sub(1).min(11)]);
    let quarter = |(y, m): (u32, u32)| format!("Q{} {y}", m.div_ceil(3));
    let year = |(y, _): (u32, u32)| y.to_string();
    let ticks = |label: &dyn Fn((u32, u32)) -> String| -> Vec<(usize, String)> {
        let mut out: Vec<(usize, String)> = Vec::new();
        for (i, ts) in timestamps.iter().enumerate() {
            if let Some(p) = ym(ts) {
                let l = label(p);
                if out.last().is_none_or(|(_, prev)| *prev != l) {
                    out.push((i, l));
                }
            }
        }
        out
    };
    let mut t = ticks(&month);
    if t.len() > 6 {
        t = ticks(&quarter);
    }
    if t.len() > 8 {
        t = ticks(&year);
    }
    Value::Object(t.into_iter().map(|(i, l)| (i.to_string(), Value::String(l))).collect())
}

/// Label, tick and gridline of a category axis at the `period_ticks` indices only
pub(super) fn apply_period_ticks(js: &JsValue, ticks: &Value) {
    let show = format!("var t = {ticks}; return t[i] !== undefined;");
    set_js_fn(
        js,
        &["xAxis", "axisLabel", "formatter"],
        "v, i",
        &format!("var t = {ticks}; return t[i] || '';"),
    );
    set_js_fn(js, &["xAxis", "axisLabel", "interval"], "i, v", &show);
    set_js_fn(js, &["xAxis", "axisTick", "interval"], "i, v", &show);
    set_js_fn(js, &["xAxis", "splitLine", "interval"], "i, v", &show);
}

/// Lines on the DPS / EHPS charts: the role played on the pull (as recorded,
/// `Role` Debug names), its legend label and colour; unknown role last
const ROLE_SERIES: [(Option<&str>, &str, &str); 4] = [
    (Some("Dps"), "DPS", "--text-red"),
    (Some("Tank"), "Tank", "--text-blue"),
    (Some("Healer"), "Healer", "--text-green"),
    (None, "Unknown role", "--text-muted"),
];

/// One point per pull where the logging character has the metric, one line
/// per role played. Each role numbers its own pulls from 1 in chronological
/// order, so the lines overlay as progressions: a shared order would stretch
/// one role's line across months of another's. The tooltip has the date.
fn metric_option(rows: &[PullRow], title: &str, pick: impl Fn(&PullRow) -> Option<i64>) -> Option<Value> {
    let series: Vec<Value> = ROLE_SERIES
        .iter()
        .filter_map(|(role, name, color)| {
            let data: Vec<Value> = rows
                .iter()
                .filter(|r| r.role.as_deref() == *role)
                .filter_map(|r| {
                    pick(r)
                        .filter(|v| *v > 0)
                        .map(|v| pull_point(r, v, formatting::format_compact(v, false)))
                })
                .collect();
            (!data.is_empty()).then(|| {
                json!({
                    // No markers; the hover dot takes the pull's kill / wipe colour
                    "type": "line", "name": name, "data": data,
                    "symbol": "circle", "symbolSize": 9, "showAllSymbol": true,
                    "emphasis": { "itemStyle": { "opacity": 1 } },
                    "itemStyle": { "color": css_var(color) },
                    "lineStyle": { "color": css_var(color), "width": 1.5 },
                })
            })
        })
        .collect();
    let count = series.iter().filter_map(|s| s["data"].as_array()).map(Vec::len).max()?;
    let mut opt = base_option(title);
    opt["_pull_tooltip"] = json!(true);
    opt["xAxis"] = pull_axis((1..=count).map(|i| i.to_string()).collect());
    opt["xAxis"]["name"] = json!("Pull #");
    opt["xAxis"]["nameLocation"] = json!("middle");
    opt["xAxis"]["nameGap"] = json!(22);
    opt["xAxis"]["nameTextStyle"] = axis_text();
    opt["grid"]["bottom"] = json!(40);
    opt["yAxis"] = value_axis();
    opt["yAxis"]["scale"] = json!(true);
    opt["dataZoom"] = json!([{ "type": "inside", "zoomOnMouseWheel": true, "moveOnMouseMove": true }]);
    // Legend only when more than one role shows; clicking an entry hides that line.
    // Under the axis labels, so it never runs into the title
    if series.len() > 1 {
        opt["legend"] =
            json!({ "bottom": 0, "left": "center", "itemWidth": 14, "itemHeight": 8, "textStyle": legend_text() });
        opt["grid"]["bottom"] = json!(58);
    }
    opt["series"] = Value::Array(series);
    Some(opt)
}

/// Kills only: time to kill per clear, in order, with the same tooltip
/// as the metric charts; y is m:ss via `_mmss`.
fn ttk_option(rows: &[PullRow]) -> Option<Value> {
    let kills: Vec<&PullRow> = rows.iter().filter(|r| r.success).collect();
    if kills.is_empty() {
        return None;
    }
    let labels: Vec<String> = kills.iter().map(|r| pull_label(&r.timestamp)).collect();
    let ticks = period_ticks(&kills.iter().map(|r| r.timestamp.as_str()).collect::<Vec<_>>());
    let data: Vec<Value> = kills
        .iter()
        .map(|r| pull_point(r, r.duration_seconds, formatting::format_duration(r.duration_seconds)))
        .collect();
    let mut opt = base_option("Time to kill");
    opt["_pull_tooltip"] = json!(true);
    opt["xAxis"] = pull_axis(labels);
    opt["_ticks"] = ticks;
    opt["_mmss"] = json!(true);
    opt["xAxis"]["axisLabel"]["align"] = json!("left");
    opt["xAxis"]["splitLine"] =
        json!({ "show": true, "lineStyle": { "color": css_var("--border-subtle"), "type": "dashed" } });
    opt["yAxis"] = value_axis();
    opt["yAxis"]["scale"] = json!(true);
    opt["dataZoom"] = json!([{ "type": "inside", "zoomOnMouseWheel": true, "moveOnMouseMove": true }]);
    opt["series"] = json!([{
        "type": "line", "name": "Time to kill", "data": data, "symbol": "circle", "symbolSize": 9, "showAllSymbol": true,
        "emphasis": { "itemStyle": { "opacity": 1 } },
        "itemStyle": { "color": css_var(KILL_COLOR) },
        // No fill: the axis does not start at zero, so an area's height would mean nothing
        "lineStyle": { "color": css_var(KILL_COLOR), "width": 1.5 },
    }]);
    Some(opt)
}

/// Raid-night key: the character and the calendar day the night started on.
/// Pulls before 06:00 belong to the previous evening, and a relog mid-night
/// (a new log file) stays in the same bar.
pub fn night_key(r: &PullRow) -> (String, String) {
    let date = r.timestamp.get(..10).unwrap_or("").to_string();
    let hour: u32 = r.timestamp.get(11..13).and_then(|h| h.parse().ok()).unwrap_or(12);
    let date = if hour < 6 { previous_day(&date) } else { date };
    (r.character.clone(), date)
}

/// `YYYY-MM-DD` minus one day, without pulling in a date crate
fn previous_day(date: &str) -> String {
    let mut parts = date.split('-').filter_map(|p| p.parse::<u32>().ok());
    let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next(), parts.next()) else {
        return date.to_string();
    };
    let days_in = |y: u32, m: u32| match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400)) => 29,
        _ => 28,
    };
    let (y, m, d) = match (m, d) {
        (1, 1) => (y - 1, 12, 31),
        (m, 1) => (y, m - 1, days_in(y, m - 1)),
        (m, d) => (y, m, d - 1),
    };
    format!("{y:04}-{m:02}-{d:02}")
}

/// One bar per raid night and character: pulls that night, grey when the
/// boss stayed up, green when it went down. Grey bars
/// piling up before a green one are the progression cost.
fn nights_option(rows: &[PullRow]) -> Option<Value> {
    let mut nights: Vec<((String, String), &str, u32, bool)> = Vec::new(); // (key, first timestamp, pulls, killed)
    for r in rows {
        let key = night_key(r);
        match nights.iter_mut().find(|n| n.0 == key) {
            Some(n) => {
                n.2 += 1;
                n.3 |= r.success;
            }
            None => nights.push((key, &r.timestamp, 1, r.success)),
        }
    }
    if nights.is_empty() {
        return None;
    }
    let labels: Vec<String> = nights.iter().map(|n| pull_label(n.1)).collect();
    let data: Vec<Value> = nights
        .iter()
        .map(|n| {
            let pick = ChartPick::Night {
                character: n.0.0.clone(),
                date: n.0.1.clone(),
            };
            if n.3 {
                json!({ "value": n.2, "pick": pick, "itemStyle": { "color": css_var(KILL_COLOR), "borderRadius": 2 } })
            } else {
                json!({ "value": n.2, "pick": pick, "itemStyle": { "color": css_var(NO_KILL_COLOR), "borderRadius": 2 } })
            }
        })
        .collect();
    let mut opt = base_option("Pulls per session");
    opt["xAxis"] = pull_axis(labels);
    opt["yAxis"] = value_axis();
    opt["yAxis"]["minInterval"] = json!(1);
    opt["dataZoom"] = json!([{ "type": "inside", "zoomOnMouseWheel": true, "moveOnMouseMove": true }]);
    opt["series"] = json!([{
        "type": "bar", "name": "Pulls", "data": data, "barMaxWidth": 28,
    }]);
    Some(opt)
}

/// Chronological copy of the resource; the table sorts its own view
fn chronological(pulls: &Resource<Option<Vec<PullRow>>>) -> Vec<PullRow> {
    let read = pulls.read();
    let mut v = read.as_ref().and_then(|p| p.clone()).unwrap_or_default();
    v.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
    v
}

/// With "Kills only" on, every row is a kill and pulls-per-night is
/// meaningless, so the third slot shows time to kill instead.
fn options(rows: &[PullRow], kills_only: bool) -> [(&'static str, Option<Value>); 3] {
    [
        (DPS_ID, metric_option(rows, "DPS", |r| r.dps)),
        (EHPS_ID, metric_option(rows, "EHPS", |r| r.ehps)),
        (
            NIGHTS_ID,
            if kills_only {
                ttk_option(rows)
            } else {
                nights_option(rows)
            },
        ),
    ]
}

#[component]
pub fn PullCharts(pulls: Resource<Option<Vec<PullRow>>>, pick: Signal<Option<ChartPick>>, kills_only: bool) -> Element {
    let [(_, dps), (_, ehps), (_, nights)] = options(&chronological(&pulls), kills_only);
    // Click handlers live as long as the component; replaced on every refresh
    let handlers: Rc<RefCell<Vec<Closure<dyn FnMut(JsValue)>>>> = use_hook(|| Rc::new(RefCell::new(Vec::new())));

    // The effect keeps its first closure, so it rebuilds from the resource
    // itself rather than capturing this render's options. The chart divs
    // exist after this render; two frames give them a size.
    let active_theme = try_use_context::<ActiveTheme>();
    use_effect(move || {
        // Colours resolve from CSS when the options are built: rebuild on a theme flip
        if let Some(ActiveTheme(t)) = active_theme {
            t.read();
        }
        let charts = options(&chronological(&pulls), kills_only);
        let handlers = handlers.clone();
        spawn(async move {
            next_animation_frame().await;
            next_animation_frame().await;
            let mut fresh = Vec::new();
            for (id, option) in &charts {
                match option {
                    Some(option) => {
                        if let (Some(chart), Some(js)) = (init_chart(id), json_to_js(option)) {
                            if let Some(ticks) = option.get("_ticks") {
                                apply_period_ticks(&js, ticks);
                            } else {
                                // Day only on the axis ("Sep 12"); the category keeps the time for the tooltip
                                set_js_fn(
                                    &js,
                                    &["xAxis", "axisLabel", "formatter"],
                                    "v",
                                    "var p = v.split(' '); return p.length > 2 ? p[0] + ' ' + p[1] : v;",
                                );
                            }
                            if option.get("_mmss").is_some() {
                                let mmss = "var m = Math.floor(v / 60), s = Math.floor(v % 60); return m + ':' + (s < 10 ? '0' : '') + s;";
                                set_js_fn(&js, &["yAxis", "axisLabel", "formatter"], "v", mmss);
                                set_js_fn(&js, &["tooltip", "valueFormatter"], "v", mmss);
                            }
                            if option.get("_pull_tooltip").is_some() {
                                set_js_fn(&js, &["tooltip", "formatter"], "params", PULL_TOOLTIP);
                            }
                            set_option_replace(&chart, &js);
                            // A click anywhere in a pull's column picks it (what the tooltip shows)
                            let handler = Closure::new(move |data: JsValue| {
                                let hit =
                                    js_sys::Reflect::get(&data, &JsValue::from_str("pick")).unwrap_or(JsValue::NULL);
                                if let Ok(hit) = serde_wasm_bindgen::from_value::<ChartPick>(hit) {
                                    // Outside the Dioxus runtime (JS callback), so never panic on a lock
                                    let _ = pick.try_write().map(|mut w| {
                                        *w = if w.as_ref() == Some(&hit) { None } else { Some(hit) };
                                    });
                                }
                            });
                            on_column_click(&chart, &handler);
                            fresh.push(handler);
                        }
                    }
                    None => dispose_chart(id),
                }
            }
            *handlers.borrow_mut() = fresh;
        });
    });
    use_drop(|| {
        for id in CHART_IDS {
            dispose_chart(id);
        }
    });

    // Still fetching: an empty card, not the "nothing recorded" text
    let loading = pulls.read().is_none();
    rsx! {
        div { class: "history-charts",
            ChartSlot { id: DPS_ID, has_data: dps.is_some(), loading, empty: "No DPS recorded for you on these pulls" }
            ChartSlot { id: EHPS_ID, has_data: ehps.is_some(), loading, empty: "No healing recorded for you on these pulls" }
            ChartSlot { id: NIGHTS_ID, has_data: nights.is_some(), loading, empty: "No pulls" }
        }
    }
}

/// The chart's DOM host, or the empty-state text. Keyed on `has_data` so the
/// host element is recreated (and the ECharts instance re-bound) on change.
#[component]
fn ChartSlot(id: &'static str, has_data: bool, loading: bool, empty: &'static str) -> Element {
    rsx! {
        if has_data {
            div { id: "{id}", class: "hist-chart-surface history-chart" }
        } else if loading {
            div { class: "hist-chart-surface history-chart" }
        } else {
            div { class: "hist-chart-surface history-chart chart-empty", "{empty}" }
        }
    }
}
