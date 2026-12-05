//! Arena win rate over time: the running win percentage after each decided
//! match (undecided ones count for neither side, as in the Record card),
//! numbered 1…n like the trend charts, against a 50 % line, over a strip
//! of one green or red cell per match. Clicking a match opens it.

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use serde_json::{Value, json};
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::Closure;

use baras_types::history::PvpMatchRow;

use super::charts::{chart_title, chart_tooltip, grid_lines};
use super::overview::short_ts;
use super::pvp_trends::{match_click, set_match_labels, use_match_opener};
use super::pvp_zoom::{PvpChartZoom, Zoomed};
use crate::components::echarts::{
    dispose_chart, escape, init_chart, json_to_js, next_animation_frame, set_js_fn, set_option_replace,
};
use crate::theme::ActiveTheme;
use crate::utils::css_var;

const CHART_ID: &str = "hist-pvp-winrate";
const LINE_COLOR: &str = "--text-blue";
const WIN_COLOR: &str = "--color-success";
const LOSS_COLOR: &str = "--color-error";

/// Reads the fields `option` puts on each point
pub(super) const TOOLTIP: &str = "var d = params.data; if (!d || !d.when) return '';\
    return '<div style=\"font-size:11px;opacity:.7;margin-bottom:2px\">#' + d.n + ' · ' + d.when + '</div>'\
      + '<div>' + d.map + ' · ' + d.result + '</div>'\
      + '<div><b>' + d.pct + ' %</b> after ' + d.record + '</div>';";

pub(super) fn option(rows: &[PvpMatchRow]) -> Option<Value> {
    let mut decided: Vec<&PvpMatchRow> = rows.iter().filter(|r| r.won.is_some()).collect();
    if decided.len() < 2 {
        return None;
    }
    decided.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
    let (mut wins, mut losses) = (0u32, 0u32);
    let (win_color, loss_color) = (css_var(WIN_COLOR), css_var(LOSS_COLOR));
    let points: Vec<Value> = decided
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let won = r.won == Some(true);
            wins += u32::from(won);
            losses += u32::from(!won);
            let pct = wins * 100 / (wins + losses);
            json!({
                "value": pct,
                "pct": pct,
                "cell": if won { &win_color } else { &loss_color },
                "n": i + 1,
                "when": short_ts(&r.timestamp),
                "map": escape(&r.map),
                "result": if won { "Win" } else { "Loss" },
                "record": format!("{wins}–{losses}"),
                "path": r.path,
                "eid": r.encounter_id,
            })
        })
        .collect();
    // The strip: the same match under each cell, value 1 so every bar is full height
    let strip: Vec<Value> = points
        .iter()
        .map(|p| {
            let mut cell = p.clone();
            cell["value"] = json!(1);
            cell["itemStyle"] = json!({ "color": p["cell"] });
            cell
        })
        .collect();
    let muted = css_var("--text-muted");
    let matches: Vec<usize> = (1..=points.len()).collect();
    Some(json!({
        "animation": false,
        "title": chart_title("Win rate over time"),
        // Chart over the strip, same width; both axes keep their slots
        // (boundaryGap) so each dot sits over its cell
        "grid": [
            { "left": 40, "right": 12, "top": 30, "bottom": 34 },
            { "left": 40, "right": 12, "bottom": 20, "height": 6 },
        ],
        "tooltip": chart_tooltip("item"),
        "xAxis": [
            { "type": "category", "data": matches, "axisLabel": { "show": false }, "axisTick": { "show": false } },
            {
                "type": "category", "gridIndex": 1, "data": matches,
                "axisLine": { "show": false }, "axisTick": { "show": false },
                "axisLabel": { "color": muted, "fontSize": 10, "hideOverlap": true },
            },
        ],
        "yAxis": [
            { "type": "value", "min": 0, "max": 100, "interval": 50, "axisLabel": { "color": muted, "fontSize": 10, "formatter": "{value} %" }, "splitLine": grid_lines() },
            { "type": "value", "gridIndex": 1, "min": 0, "max": 1, "show": false },
        ],
        "series": [
            {
                "type": "line", "name": "Win rate", "data": points, "symbol": "circle", "symbolSize": 4, "showAllSymbol": true,
                "itemStyle": { "color": css_var(LINE_COLOR) }, "lineStyle": { "color": css_var(LINE_COLOR), "width": 1.5 },
                "markLine": {
                    "silent": true, "symbol": "none", "label": { "show": false },
                    "lineStyle": { "color": muted, "type": "dashed", "width": 1 },
                    "data": [{ "yAxis": 50 }],
                },
            },
            {
                "type": "bar", "name": "Result", "data": strip, "xAxisIndex": 1, "yAxisIndex": 1,
                "barCategoryGap": "15%",
            },
        ],
    }))
}

/// The dialog's layout: larger text, a taller strip, finer percent steps,
/// and wheel/drag zoom moving the chart and strip together
pub(super) fn enlarge(opt: &mut Value) {
    opt["grid"] = json!([
        { "left": 56, "right": 20, "top": 40, "bottom": 44 },
        { "left": 56, "right": 20, "bottom": 24, "height": 10 },
    ]);
    opt["xAxis"][1]["axisLabel"]["fontSize"] = json!(11);
    opt["yAxis"][0]["axisLabel"]["fontSize"] = json!(11);
    opt["yAxis"][0]["interval"] = json!(25);
    opt["dataZoom"] =
        json!([{ "type": "inside", "xAxisIndex": [0, 1], "zoomOnMouseWheel": true, "moveOnMouseMove": true }]);
}

#[component]
pub(super) fn WinRateChart(rows: ReadSignal<Vec<PvpMatchRow>>) -> Element {
    let clicked = use_match_opener();
    let has_data = rows.read().iter().filter(|r| r.won.is_some()).count() >= 2;
    let handler: Rc<RefCell<Option<Closure<dyn FnMut(JsValue)>>>> = use_hook(|| Rc::new(RefCell::new(None)));
    let mut zoomed = use_signal(|| false);
    let active_theme = try_use_context::<ActiveTheme>();
    use_effect(move || {
        // Colours resolve from CSS when the option is built: rebuild on a theme flip
        if let Some(ActiveTheme(t)) = active_theme {
            t.read();
        }
        let option = option(&rows.read());
        let handler = handler.clone();
        spawn(async move {
            // The host exists after this render; two frames give it a size
            next_animation_frame().await;
            next_animation_frame().await;
            let Some(option) = option else {
                return dispose_chart(CHART_ID);
            };
            if let (Some(chart), Some(js)) = (init_chart(CHART_ID), json_to_js(&option)) {
                set_js_fn(&js, &["tooltip", "formatter"], "params", TOOLTIP);
                set_match_labels(&js, &option, 8);
                set_option_replace(&chart, &js);
                *handler.borrow_mut() = Some(match_click(&chart, clicked));
            }
        });
    });
    use_drop(|| dispose_chart(CHART_ID));

    rsx! {
        if has_data {
            // Expand button in the corner, as on the trend tiles
            div { class: "pvp-trend-tile pvp-winrate",
                div { id: CHART_ID, class: "hist-chart-surface pvp-winrate-chart" }
                button { class: "btn btn-xs btn-ghost pvp-trend-expand", title: "Show this chart larger",
                    onclick: move |_| zoomed.set(true),
                    i { class: "fa-solid fa-up-right-and-down-left-from-center" }
                }
            }
            if zoomed() {
                PvpChartZoom { rows, european: false, chart: Zoomed::WinRate, on_close: move |_| zoomed.set(false) }
            }
        } else {
            div { class: "hist-chart-surface pvp-winrate chart-empty", "Win rate needs two decided matches" }
        }
    }
}
