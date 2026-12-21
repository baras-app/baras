//! Matches are numbered 1…n in time order: a time axis would squeeze a night into one column and stretch the months without any.

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use serde_json::{Value, json};
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::Closure;

use baras_types::formatting;
use baras_types::history::{PvpMatchRow, PvpStats};

use super::charts::{axis_text, chart_title, chart_tooltip, grid_lines};
use super::overview::short_ts;
use super::pvp_zoom::{PvpChartZoom, Zoomed};
use crate::components::echarts::{
    dispose_chart, escape, init_chart, json_to_js, next_animation_frame, on_column_click, set_js_fn, set_option_replace,
};
use crate::components::use_file_opener;
use crate::theme::ActiveTheme;
use crate::utils::css_var;

// HTML, so the theme's variables resolve there
const WIN_COLOR: &str = "var(--color-success)";
const LOSS_COLOR: &str = "var(--color-error)";
const UNDECIDED_COLOR: &str = "var(--text-muted)";

/// `color` is a theme token saying what kind of number it is (each chart has one series)
pub(super) struct Metric {
    id: &'static str,
    pub(super) title: &'static str,
    pub(super) pick: fn(&PvpStats) -> i64,
    pub(super) color: &'static str,
    pub(super) compact: bool,
    pub(super) best: bool,
}

pub(super) const METRICS: [Metric; 8] = [
    Metric {
        id: "hist-pvp-damage",
        title: "Damage",
        pick: |s| s.damage,
        color: "--metric-damage",
        compact: true,
        best: true,
    },
    Metric {
        id: "hist-pvp-healing",
        title: "Healing",
        pick: |s| s.healing,
        color: "--metric-healing",
        compact: true,
        best: true,
    },
    Metric {
        id: "hist-pvp-protection",
        title: "Protection",
        pick: |s| s.protection,
        color: "--metric-shield",
        compact: true,
        best: true,
    },
    Metric {
        id: "hist-pvp-taken",
        title: "Damage taken",
        pick: |s| s.taken,
        color: "--metric-taken",
        compact: true,
        best: false,
    },
    Metric {
        id: "hist-pvp-kb",
        title: "Killing blows",
        pick: |s| i64::from(s.killing_blows),
        color: "--text-blue",
        compact: false,
        best: true,
    },
    Metric {
        id: "hist-pvp-pk",
        title: "Participation kills",
        pick: |s| i64::from(s.participation_kills),
        color: "--text-blue",
        compact: false,
        best: true,
    },
    Metric {
        id: "hist-pvp-deaths",
        title: "Deaths",
        pick: |s| i64::from(s.deaths),
        color: "--color-error",
        compact: false,
        best: false,
    },
    Metric {
        id: "hist-pvp-medals",
        title: "Medals",
        pick: |s| i64::from(s.medals),
        color: "--text-blue",
        compact: false,
        best: true,
    },
];

pub(super) const TOOLTIP: &str = "var d = params.data; if (!d || !d.when) return '';\
    return '<div style=\"font-size:11px;opacity:.7;margin-bottom:2px\">#' + d.n + ' · ' + d.when + '</div>'\
      + '<div>' + d.map + (d.result ? ' · <span style=\"color:' + d.rc + '\">' + d.result + '</span>' : '') + '</div>'\
      + '<div><b>' + d.shown + '</b> ' + params.seriesName + '</div>'\
      + '<div style=\"font-size:11px;opacity:.75;margin-top:3px\">'\
      + (d.trend ? d.window + '-match average: <b>' + d.trend + '</b><br>' : '')\
      + 'Overall average: <b>' + d.mean + '</b></div>';";

/// On fewer matches, a running average only wobbles with each match
const TREND_MIN: usize = 30;

/// A tenth of the matches, within 5..=25, so the line smooths about as much at 40 matches as at 400
fn trend_window(matches: usize) -> usize {
    (matches / 10).clamp(5, 25)
}

/// Straight segments, so the line never swings past the values it averages
fn running_average(values: &[i64], window: usize) -> Vec<f64> {
    (0..values.len())
        .map(|i| {
            let from = (i + 1).saturating_sub(window);
            values[from..=i].iter().sum::<i64>() as f64 / (i + 1 - from) as f64
        })
        .collect()
}

pub(super) const AXIS_COMPACT: &str = "return v >= 1e6 ? (v / 1e6) + 'M' : v >= 1e3 ? (v / 1e3) + 'K' : v;";

/// Round match numbers only, at most `max_labels`: ECharts packs in every label that fits. With several x axes the last carries the labels
pub(super) fn set_match_labels(js: &JsValue, option: &Value, max_labels: usize) {
    let (axis, index) = match option["xAxis"].as_array() {
        Some(axes) => (
            axes.last().unwrap_or(&Value::Null),
            Some((axes.len().max(1) - 1).to_string()),
        ),
        None => (&option["xAxis"], None),
    };
    let matches = axis["data"].as_array().map_or(0, Vec::len);
    let step = (0..)
        .flat_map(|e| [1, 2, 5].map(|m| m * 10usize.pow(e)))
        .find(|s| matches / s <= max_labels)
        .unwrap_or(1);
    let path: Vec<&str> = ["xAxis"]
        .into_iter()
        .chain(index.as_deref())
        .chain(["axisLabel", "interval"])
        .collect();
    set_js_fn(js, &path, "i", &format!("return (i + 1) % {step} === 0;"));
}

pub(super) fn chronological(rows: &[PvpMatchRow]) -> Vec<(&PvpMatchRow, PvpStats)> {
    let mut v: Vec<(&PvpMatchRow, PvpStats)> = rows.iter().filter_map(|r| r.stats.map(|s| (r, s))).collect();
    v.sort_by(|a, b| a.0.timestamp.cmp(&b.0.timestamp));
    v
}

fn result_of(r: &PvpMatchRow) -> (&'static str, &'static str) {
    match r.won {
        _ if !r.arena => ("", ""),
        Some(true) => ("Win", WIN_COLOR),
        Some(false) => ("Loss", LOSS_COLOR),
        None => ("Undecided", UNDECIDED_COLOR),
    }
}

pub(super) fn shown(v: i64, compact: bool, european: bool) -> String {
    if compact {
        formatting::format_compact(v, european)
    } else {
        v.to_string()
    }
}

pub(super) fn option(m: &Metric, matches: &[(&PvpMatchRow, PvpStats)], european: bool) -> Value {
    let values: Vec<i64> = matches.iter().map(|(_, s)| (m.pick)(s)).collect();
    let mean = values.iter().sum::<i64>() as f64 / values.len().max(1) as f64;
    let trend = (values.len() >= TREND_MIN).then(|| trend_window(values.len()));
    let averages = trend.map(|w| running_average(&values, w)).unwrap_or_default();
    // Counts average to fractions ("2.4"); totals stay compact
    let avg = |v: f64| {
        if m.compact {
            shown(v.round() as i64, true, european)
        } else {
            formatting::format_decimal(v as f32, 1, european)
        }
    };
    let mean_shown = avg(mean);
    let points: Vec<Value> = matches
        .iter()
        .zip(&values)
        .enumerate()
        .map(|(i, ((r, _), &v))| {
            let (result, rc) = result_of(r);
            json!({
                "value": v,
                "n": i + 1,
                "when": short_ts(&r.timestamp),
                "map": escape(&r.map),
                "result": result,
                "rc": rc,
                "shown": shown(v, m.compact, european),
                "trend": averages.get(i).map(|a| avg(*a)),
                "window": trend,
                "mean": mean_shown,
                "path": r.path,
                "eid": r.encounter_id,
            })
        })
        .collect();
    let title = format!("{} · avg {mean_shown}", m.title);
    let faded = if trend.is_some() { 0.3 } else { 1.0 };
    let color = css_var(m.color);
    let raw = if m.compact {
        json!({
            "type": "line", "name": m.title, "data": points, "symbol": "circle", "symbolSize": 4, "showAllSymbol": trend.is_none(),
            "itemStyle": { "color": color, "opacity": faded }, "lineStyle": { "color": color, "width": 1.5, "opacity": faded },
        })
    } else {
        json!({ "type": "bar", "name": m.title, "data": points, "barMaxWidth": 10, "itemStyle": { "color": color, "opacity": 0.8 * faded } })
    };
    let mut series = vec![raw];
    if let Some(window) = trend {
        series.push(json!({
            "type": "line", "name": format!("{window}-match average"), "data": averages,
            "silent": true, "showSymbol": false, "z": 3, "lineStyle": { "color": color, "width": 2 },
        }));
    }
    let muted = css_var("--text-muted");
    json!({
        "animation": false,
        "title": chart_title(&title),
        "grid": { "left": 40, "right": 10, "top": 30, "bottom": 20 },
        "tooltip": chart_tooltip("item"),
        "xAxis": {
            "type": "category",
            "data": (1..=values.len()).collect::<Vec<_>>(),
            // Bars sit in their slots; dots run edge to edge
            "boundaryGap": !m.compact,
            "axisLabel": { "color": muted, "fontSize": 10, "hideOverlap": true },
            "axisTick": { "show": false },
        },
        "yAxis": { "type": "value", "min": 0, "minInterval": 1, "splitNumber": 1, "axisLabel": axis_text(), "splitLine": grid_lines() },
        "series": series,
    })
}

/// Chart clicks arrive outside the Dioxus runtime: they only set the returned signal, and this hook's effect does the open
pub(super) fn use_match_opener() -> Signal<Option<(String, u64)>> {
    let opener = use_file_opener();
    let mut clicked = use_signal(|| None::<(String, u64)>);
    use_effect(move || {
        if let Some((path, eid)) = clicked() {
            clicked.set(None);
            if !opener.busy() {
                opener.open(path, Some(eid));
            }
        }
    });
    clicked
}

pub(super) fn match_click(chart: &JsValue, mut clicked: Signal<Option<(String, u64)>>) -> Closure<dyn FnMut(JsValue)> {
    let handler = Closure::new(move |d: JsValue| {
        let get = |k: &str| js_sys::Reflect::get(&d, &JsValue::from_str(k)).ok();
        if let (Some(path), Some(eid)) = (
            get("path").and_then(|p| p.as_string()),
            get("eid").and_then(|e| e.as_f64()),
        ) {
            let _ = clicked.try_write().map(|mut w| *w = Some((path, eid as u64)));
        }
    });
    on_column_click(chart, &handler);
    handler
}

#[component]
pub(super) fn PvpTrends(rows: ReadSignal<Vec<PvpMatchRow>>) -> Element {
    let european = crate::state::use_european();
    let clicked = use_match_opener();
    let has_data = rows.read().iter().filter(|r| r.stats.is_some()).count() >= 2;
    // The effect keeps its first closure: read the plain prop through a memo
    let eu = use_memo(use_reactive!(|european| european));
    let handlers: Rc<RefCell<Vec<Closure<dyn FnMut(JsValue)>>>> = use_hook(|| Rc::new(RefCell::new(Vec::new())));
    let mut zoomed = use_signal(|| None::<usize>);
    let active_theme = try_use_context::<ActiveTheme>();
    use_effect(move || {
        // Colors resolve from CSS when the options are built: rebuild on a theme flip
        if let Some(ActiveTheme(t)) = active_theme {
            t.read();
        }
        let european = eu();
        let rows = rows.read();
        let matches = chronological(&rows);
        let options: Vec<(&'static str, Option<Value>)> = METRICS
            .iter()
            .map(|m| (m.id, (matches.len() >= 2).then(|| option(m, &matches, european))))
            .collect();
        let handlers = handlers.clone();
        spawn(async move {
            // The hosts exist after this render; two frames give them a size
            next_animation_frame().await;
            next_animation_frame().await;
            let mut fresh = Vec::new();
            for (id, option) in &options {
                let Some(option) = option else {
                    dispose_chart(id);
                    continue;
                };
                let (Some(chart), Some(js)) = (init_chart(id), json_to_js(option)) else {
                    continue;
                };
                set_js_fn(&js, &["tooltip", "formatter"], "params", TOOLTIP);
                set_js_fn(&js, &["yAxis", "axisLabel", "formatter"], "v", AXIS_COMPACT);
                set_match_labels(&js, option, 5);
                set_option_replace(&chart, &js);
                let handler = match_click(&chart, clicked);
                fresh.push(handler);
            }
            *handlers.borrow_mut() = fresh;
        });
    });
    use_drop(|| {
        for m in &METRICS {
            dispose_chart(m.id);
        }
    });

    rsx! {
        if has_data {
            div { class: "pvp-trends",
                for (i, m) in METRICS.iter().enumerate() {
                    div { key: "{m.id}", class: "pvp-trend-tile",
                        div { id: m.id, class: "hist-chart-surface pvp-trend" }
                        button { class: "btn btn-xs btn-ghost pvp-trend-expand", title: "Show this chart larger",
                            onclick: move |_| zoomed.set(Some(i)),
                            i { class: "fa-solid fa-up-right-and-down-left-from-center" }
                        }
                    }
                }
            }
            if let Some(i) = zoomed() {
                PvpChartZoom { rows, chart: Zoomed::Metric(i), on_close: move |_| zoomed.set(None) }
            }
        }
    }
}
