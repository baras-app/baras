//! Over Time card of the Compare pop-up, from each side's running totals:
//! the running rate, as a meter shows it, then the lead of the opened pull
//! around 0. Dummy parses also show each bucket's rate under the running one.
//! A click on either centers the rotation's window there.

use dioxus::prelude::*;
use serde_json::{Value, json};

use baras_types::TimeSeriesPoint;
use baras_types::formatting::{format_thousands, format_thousands_eu};

use super::metric::Metric;
use super::rotation::VIEW_SECS;
use crate::components::echarts::{
    TOOLTIP_ROWS_JS, dispose_chart, escape, init_chart, json_to_js, next_animation_frame, register_x_click, set_js_fn,
    set_option_replace,
};
use crate::components::history::{axis_text, chart_tooltip, grid_lines, legend_text};
use crate::theme::ActiveTheme;
use crate::utils::css_var;

const RATE_ID: &str = "compare-rate";
const LEAD_ID: &str = "compare-lead";
/// The running rate swings wildly over the first seconds: it starts here
const RATE_FROM_SECS: f64 = 5.0;
/// m:ss of a value in seconds
const CLOCK: &str = "var s = Math.floor(v % 60); return Math.floor(v / 60) + ':' + (s < 10 ? '0' : '') + s;";
/// 1.2K, 3.4M, signed
const SHORT: &str = "var a = Math.abs(v), s = v < 0 ? '-' : '';\
    return a >= 1e6 ? s + (a / 1e6) + 'M' : a >= 1e3 ? s + (a / 1e3) + 'K' : v;";
/// The time under the pointer, then each side's running rate, then its burst
/// (series after the first two); rows as in the Data Explorer's charts
const TOOLTIP: &str = "var v = params[0].axisValue, s = Math.floor(v % 60);\
    var r = tipHead(Math.floor(v / 60) + ':' + (s < 10 ? '0' : '') + s);\
    params.forEach(function (p) {\
      r += tipRow(p.marker + esc(p.seriesName) + (p.seriesIndex > 1 ? ' Burst' : ''), p.value[2]);\
    });\
    return r;";
/// The time under the pointer, then who is ahead and by how much: both halves
/// carry the same words
const LEAD_TOOLTIP: &str = "var v = params[0].axisValue, s = Math.floor(v % 60);\
    return tipHead(Math.floor(v / 60) + ':' + (s < 10 ? '0' : '') + s) + tipRow(params[0].value[2], params[0].value[3]);";

/// A whole number with thousands separators, as the Data Explorer's tooltips show it
fn whole(v: f64, european: bool) -> String {
    match v.round() as i32 {
        0 => "0".to_string(),
        n => format_thousands_eu(&format_thousands(n), european),
    }
}

/// `(seconds into the window, running total)` of one side
fn totals(points: &[TimeSeriesPoint], start: f64) -> Vec<(f64, f64)> {
    points
        .iter()
        .map(|p| (p.bucket_start_ms as f64 / 1000.0 - start, p.total_value))
        .collect()
}

/// The running total at `t`, between the points around it
fn total_at(line: &[(f64, f64)], t: f64) -> Option<f64> {
    let i = line.iter().position(|&(x, _)| x >= t)?;
    let (x1, y1) = line[i];
    let Some(&(x0, y0)) = i.checked_sub(1).and_then(|j| line.get(j)) else {
        return Some(y1);
    };
    Some(y0 + (y1 - y0) * (t - x0) / (x1 - x0).max(f64::EPSILON))
}

/// The running rate of one side: total so far over time so far
fn rate_series(name: &str, line: &[(f64, f64)], color: &str, european: bool) -> Value {
    let data: Vec<Value> = line
        .iter()
        .filter(|&&(t, _)| t >= RATE_FROM_SECS)
        .map(|&(t, total)| json!([t, total / t, whole(total / t, european)]))
        .collect();
    json!({ "name": name, "type": "line", "data": data, "showSymbol": false, "color": color, "lineStyle": { "width": 1.5 } })
}

/// Each bucket of one side as a rate, under its running rate: the bursts.
/// Same name as the side's line, so its legend entry shows and hides both
fn burst_series(name: &str, line: &[(f64, f64)], color: &str, european: bool) -> Value {
    let data: Vec<Value> = line
        .windows(2)
        .map(|w| {
            let rate = (w[1].1 - w[0].1) / (w[1].0 - w[0].0).max(f64::EPSILON);
            json!([w[1].0, rate, whole(rate, european)])
        })
        .collect();
    json!({
        "name": name,
        "type": "line",
        "data": data,
        "showSymbol": false,
        "color": color,
        "lineStyle": { "width": 1, "opacity": 0.6 },
        "areaStyle": { "opacity": 0.15 },
        "z": 1,
    })
}

/// Words for the lead's sign: who is ahead, or who took more
fn lead_words(metric: Metric) -> (&'static str, &'static str) {
    match metric {
        Metric::Taken => ("Taken Difference", "took more"),
        Metric::HealingTaken => ("Healing Taken Difference", "received more"),
        Metric::Damage => ("Damage Lead", "ahead"),
        Metric::BossDamage => ("Boss Damage Lead", "ahead"),
        Metric::Healing => ("Healing Lead", "ahead"),
        Metric::Threat => ("Threat Lead", "ahead"),
        Metric::Apm => ("Actions Lead", "ahead"),
    }
}

/// The opened pull's total minus the other's, while both pulls last: one
/// series above 0 and one below
fn lead_series(a: &[(f64, f64)], b: &[(f64, f64)], names: &(String, String), metric: Metric, european: bool) -> Value {
    let end = a.last().map_or(0.0, |p| p.0).min(b.last().map_or(0.0, |p| p.0));
    let verb = lead_words(metric).1;
    // Who leads, in words, and by how much
    let lead: Vec<(f64, f64, String, String)> = a
        .iter()
        .filter(|&&(t, _)| t <= end)
        .filter_map(|&(t, total)| {
            let d = total - total_at(b, t)?;
            let who = match d {
                d if d > 0.0 => format!("{} {verb} by", escape(&names.0)),
                d if d < 0.0 => format!("{} {verb} by", escape(&names.1)),
                _ => "Even".to_string(),
            };
            let by = if d == 0.0 {
                String::new()
            } else {
                whole(d.abs(), european)
            };
            Some((t, d, who, by))
        })
        .collect();
    // Each side's half in that side's color, as everywhere else in the pop-up.
    // Where a half is 0 between two zeros it is left out, so no flat line runs
    // along the axis; its ends stay, so the fill meets 0 where the lead flips.
    let part = |color: &str, clamp: fn(f64) -> f64| {
        let v: Vec<f64> = lead.iter().map(|(_, d, _, _)| clamp(*d)).collect();
        let zero = |i: usize| v.get(i).is_none_or(|x| *x == 0.0);
        let data: Vec<Value> = lead
            .iter()
            .enumerate()
            .map(
                |(i, (t, _, who, by))| match zero(i) && zero(i.wrapping_sub(1)) && zero(i + 1) {
                    true => json!([t, null, who, by]),
                    false => json!([t, v[i], who, by]),
                },
            )
            .collect();
        json!({
            "type": "line",
            "data": data,
            "showSymbol": false,
            "color": color,
            "lineStyle": { "width": 1.5 },
            "areaStyle": { "opacity": 0.25 },
        })
    };
    let (c1, c2) = side_colors();
    let mut up = part(&c1, |d| d.max(0.0));
    up["markLine"] = json!({
        "silent": true,
        "symbol": "none",
        "label": { "show": false },
        "lineStyle": { "color": css_var("--text-muted"), "type": "solid", "width": 1 },
        "data": [{ "yAxis": 0 }],
    });
    json!([up, part(&c2, |d| d.min(0.0))])
}

/// A's color, the theme's accent, and B's, its opposite; the pop-up hands B to
/// its CSS as `--compare-b`
pub(super) fn side_colors() -> (String, String) {
    let accent = css_var("--accent-rgb");
    let b = opposite(&accent).unwrap_or_else(|| css_var("--text-muted"));
    (format!("rgb({accent})"), b)
}

/// An "r, g, b" color with its hue turned 180°, saturation and lightness kept:
/// each channel becomes max + min − itself. None for a gray, which has no hue
fn opposite(rgb: &str) -> Option<String> {
    let c: Vec<u16> = rgb.split(',').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
    let [r, g, b] = c[..] else { return None };
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    (hi != lo).then(|| format!("rgb({}, {}, {})", hi + lo - r, hi + lo - g, hi + lo - b))
}

/// Shared parts of both charts: grid, time axis, tooltip
fn base(max_t: f64, top: u32) -> Value {
    json!({
        "animation": false,
        "grid": { "left": 64, "right": 16, "top": top, "bottom": 24 },
        "tooltip": chart_tooltip("axis"),
        "xAxis": { "type": "value", "min": 0, "max": max_t, "axisLabel": axis_text(), "splitLine": { "show": false } },
    })
}

fn y_axis(name: &str) -> Value {
    json!({
        "type": "value",
        "name": name,
        "nameLocation": "end",
        "nameTextStyle": { "color": css_var("--text-primary"), "fontSize": 12, "fontWeight": 600, "align": "left" },
        "axisLabel": axis_text(),
        "splitLine": grid_lines(),
        // The charts are short: a few labels, not one every gridline ECharts would pick
        "splitNumber": 3,
    })
}

/// Renders `option` into `id` with the shared formatters and the click to jump
fn render(id: &str, option: &Value, jump: Option<Signal<f32>>, tooltip: &str) {
    let (Some(chart), Some(js)) = (init_chart(id), json_to_js(option)) else {
        return;
    };
    set_js_fn(
        &js,
        &["tooltip", "formatter"],
        "params",
        &format!("{TOOLTIP_ROWS_JS}{tooltip}"),
    );
    set_js_fn(&js, &["xAxis", "axisLabel", "formatter"], "v", CLOCK);
    // One value axis, or a list of them
    match option["yAxis"].as_array() {
        Some(axes) => {
            for i in 0..axes.len() {
                set_js_fn(&js, &["yAxis", &i.to_string(), "axisLabel", "formatter"], "v", SHORT);
            }
        }
        None => set_js_fn(&js, &["yAxis", "axisLabel", "formatter"], "v", SHORT),
    }
    set_option_replace(&chart, &js);
    if let Some(mut at) = jump {
        register_x_click(id, &chart, move |x| at.set(x as f32 - VIEW_SECS / 2.0));
    }
}

/// Running rate and lead of both pulls; `start_*` is where each side's window
/// begins. `jump` is the rotation's window, when the player view shows one.
#[component]
pub(super) fn OverTime(
    a: Vec<TimeSeriesPoint>,
    b: Vec<TimeSeriesPoint>,
    start_a: f64,
    start_b: f64,
    metric: Metric,
    names: (String, String),
    european: bool,
    #[props(default)] jump: Option<Signal<f32>>,
    /// One player per side: each side's bursts under its running rate
    #[props(default)]
    burst: bool,
) -> Element {
    // Props are plain values and the effect keeps its first closure, so it
    // reads them through a memo
    let data = use_memo(use_reactive!(|(
        a,
        b,
        start_a,
        start_b,
        metric,
        names,
        european,
        burst,
    )| (
        a, b, start_a, start_b, metric, names, european, burst
    )));
    let active_theme = try_use_context::<ActiveTheme>();
    use_effect(move || {
        // Colors resolve from CSS when the option is built: rebuild on a theme flip
        if let Some(ActiveTheme(t)) = active_theme {
            t.read();
        }
        let (a, b, start_a, start_b, metric, names, european, burst) = data();
        spawn(async move {
            // The hosts exist after this render; two frames give them a size
            next_animation_frame().await;
            next_animation_frame().await;
            let (la, lb) = (totals(&a, start_a), totals(&b, start_b));
            let max_t = la.last().map_or(0.0, |p| p.0).max(lb.last().map_or(0.0, |p| p.0));
            let (c1, c2) = side_colors();
            let mut rate = base(max_t, 34);
            rate["legend"] = json!({ "top": 4, "right": 10, "textStyle": legend_text() });
            let running = y_axis(&format!("Running {}", metric.unit()));
            let mut series = vec![
                rate_series(&names.0, &la, &c1, european),
                rate_series(&names.1, &lb, &c2, european),
            ];
            if burst {
                // One player per side: each pull's bursts under its rate, on their
                // own axis as in the Data Explorer (burst left, running rate right).
                // The legend moves to the middle, clear of both axis names
                if let Some(l) = rate["legend"].as_object_mut() {
                    l.remove("right");
                }
                rate["legend"]["left"] = json!("center");
                let mut right = running;
                right["position"] = json!("right");
                right["splitLine"] = json!({ "show": false });
                right["nameTextStyle"]["align"] = json!("right");
                rate["yAxis"] = json!([y_axis(&format!("Burst {}", metric.unit())), right]);
                rate["grid"]["right"] = json!(56);
                for s in &mut series {
                    s["yAxisIndex"] = json!(1);
                }
                series.push(burst_series(&names.0, &la, &c1, european));
                series.push(burst_series(&names.1, &lb, &c2, european));
            } else {
                rate["yAxis"] = running;
            }
            rate["series"] = json!(series);
            render(RATE_ID, &rate, jump, TOOLTIP);

            let mut lead = base(max_t, 30);
            // Times line up under the rate chart, which has a right axis with bursts
            lead["grid"]["right"] = rate["grid"]["right"].clone();
            lead["yAxis"] = y_axis(lead_words(metric).0);
            lead["series"] = lead_series(&la, &lb, &names, metric, european);
            render(LEAD_ID, &lead, jump, LEAD_TOOLTIP);
        });
    });
    use_drop(|| {
        dispose_chart(RATE_ID);
        dispose_chart(LEAD_ID);
    });
    let (class, title) = match jump {
        Some(_) => (
            "hist-chart-surface compare-jump",
            "Click to show the rotation at this time",
        ),
        None => ("hist-chart-surface", ""),
    };
    rsx! {
        div { id: RATE_ID, class: "{class} compare-chart", title }
        div { id: LEAD_ID, class: "{class} compare-lead-chart", title }
    }
}

#[cfg(test)]
mod side_color_tests {
    use super::*;

    #[test]
    fn b_is_the_accent_turned_half_way_round() {
        // Pure blue's opposite is yellow, as bright and as saturated
        assert_eq!(opposite("0, 0, 255"), Some("rgb(255, 255, 0)".to_string()));
        // A gray accent has no hue to turn: nothing, so the caller falls back
        assert_eq!(opposite("128, 128, 128"), None);
        assert_eq!(opposite(""), None);
    }
}
