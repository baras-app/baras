//! Dummy Parses trend: DPS on every counted kill, one line per discipline
//! with its mirror ("Lightning / Telekinetics"). Each discipline numbers its
//! own kills from 1, so the lines overlay as progressions: a shared order
//! (or time) would stretch one class's line across months of another's.

use dioxus::prelude::*;
use serde_json::{Value, json};

use baras_types::formatting;
use baras_types::history::{DummyRow, discipline_mirror};

use super::overview::short_ts;
use crate::components::echarts::{
    dispose_chart, escape, init_chart, json_to_js, next_animation_frame, set_js_fn, set_option_replace,
};
use crate::theme::ActiveTheme;
use crate::utils::css_var;

const CHART_ID: &str = "hist-dummy-trend";

/// Reads the fields `trend_option` puts on every point
const TOOLTIP: &str = "var d = params.data;\
    return '<div style=\"font-size:11px;opacity:.7;margin-bottom:2px\">' + d.when + '</div>'\
      + '<div>' + params.marker + params.seriesName + '</div>'\
      + '<div><b>' + d.shown + '</b> DPS · ' + d.who + '</div>';";

/// Line name of a discipline: both names of its mirror pair
fn line_name(discipline: &str) -> String {
    match discipline_mirror(discipline) {
        Some((imp, rep)) => format!("{imp} / {rep}"),
        None => discipline.to_string(),
    }
}

/// None with fewer than two kills: a single point is not a trend
fn trend_option(rows: &[DummyRow], european: bool) -> Option<Value> {
    let mut rows: Vec<&DummyRow> = rows.iter().filter(|r| r.discipline.is_some()).collect();
    if rows.len() < 2 {
        return None;
    }
    rows.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
    let mut lines: Vec<(String, Vec<Value>)> = Vec::new();
    for r in rows {
        let name = line_name(r.discipline.as_deref().unwrap_or_default());
        let point = json!({
            "value": r.dps,
            "shown": formatting::format_compact(r.dps, european),
            "who": escape(&r.character),
            "when": short_ts(&r.timestamp),
        });
        match lines.iter_mut().find(|(n, _)| *n == name) {
            Some((_, points)) => points.push(point),
            None => lines.push((name, vec![point])),
        }
    }
    // Most kills first, as in the discipline table
    lines.sort_by_key(|(_, points)| std::cmp::Reverse(points.len()));
    let count = lines.first().map_or(0, |(_, points)| points.len());

    let muted = css_var("--text-muted");
    let series: Vec<Value> = lines
        .into_iter()
        .map(|(name, data)| json!({ "name": name, "type": "line", "data": data, "symbol": "circle", "symbolSize": 7, "showAllSymbol": true, "lineStyle": { "width": 1.5 } }))
        .collect();
    Some(json!({
        "animation": false,
        "grid": { "left": 52, "right": 16, "top": 34, "bottom": 40 },
        "title": { "text": "DPS by Discipline", "left": 10, "top": 6, "textStyle": { "color": css_var("--text-primary"), "fontSize": 12 } },
        "legend": { "type": "scroll", "top": 4, "left": 150, "right": 10, "textStyle": { "color": css_var("--text-secondary"), "fontSize": 11 }, "pageIconColor": muted, "pageTextStyle": { "color": muted } },
        "tooltip": { "trigger": "item", "backgroundColor": css_var("--bg-elevated"), "borderColor": css_var("--border-strong"), "textStyle": { "color": css_var("--text-primary") } },
        "xAxis": {
            "type": "category",
            "data": (1..=count).collect::<Vec<_>>(),
            "name": "Parse #",
            "nameLocation": "middle",
            "nameGap": 22,
            "nameTextStyle": { "color": muted, "fontSize": 10 },
            "boundaryGap": false,
            "axisLabel": { "color": muted, "fontSize": 10 },
            "axisTick": { "alignWithLabel": true },
            "splitLine": { "show": true, "lineStyle": { "color": css_var("--border-subtle") } },
        },
        "yAxis": { "type": "value", "scale": true, "axisLabel": { "color": muted, "fontSize": 10 }, "splitLine": { "lineStyle": { "color": css_var("--border-subtle") } } },
        "series": series,
    }))
}

#[component]
pub(super) fn DummyTrend(rows: Vec<DummyRow>, european: bool) -> Element {
    let has_data = rows.iter().filter(|r| r.discipline.is_some()).count() >= 2;
    // Props are plain values and the effect keeps its first closure, so it
    // reads them through a memo
    let data = use_memo(use_reactive!(|(rows, european)| (rows, european)));
    let active_theme = try_use_context::<ActiveTheme>();
    use_effect(move || {
        // Colours resolve from CSS when the option is built: rebuild on a theme flip
        if let Some(ActiveTheme(t)) = active_theme {
            t.read();
        }
        let (rows, european) = data();
        let option = trend_option(&rows, european);
        spawn(async move {
            // The host exists after this render; two frames give it a size
            next_animation_frame().await;
            next_animation_frame().await;
            let Some(option) = option else {
                return dispose_chart(CHART_ID);
            };
            if let (Some(chart), Some(js)) = (init_chart(CHART_ID), json_to_js(&option)) {
                set_js_fn(&js, &["tooltip", "formatter"], "params", TOOLTIP);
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
        if has_data {
            div { class: "history-charts",
                div { id: CHART_ID, class: "history-chart" }
            }
        }
    }
}
