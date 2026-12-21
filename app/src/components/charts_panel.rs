use dioxus::prelude::*;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::api::{self, EffectChartData, EffectWindow, HpPoint, TimeRange, TimeSeriesPoint};
use crate::components::ability_icon::AbilityIcon;
use crate::components::ability_naming::{AbilityNamingPills, DEFENSIVE_ONLY, DefensivePill};
use crate::components::echarts::{
    TOOLTIP_ROWS_JS, activate_brush, apply_brush_config, dispose_chart, get_chart, init_chart, json_to_js,
    next_animation_frame, register_brush_handler, set_chart_option, set_js_fn,
};
use crate::components::mirror_names::{display_id, display_name};
use crate::components::segmented::Segmented;
use crate::theme::ActiveTheme;
use crate::utils::css_var;
use baras_types::formatting;

/// Effects table source filter: (value, label)
const SOURCE_FILTERS: [(&str, &str); 4] = [
    ("all", "All"),
    ("self", "Self"),
    ("other_players", "Player"),
    ("npcs", "NPC"),
];

/// Fill opacity under a series line
const AREA_OPACITY: f64 = 0.15;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum EffectSort {
    Name,
    Applications,
    Uptime,
    #[default]
    Pct,
}

fn merge_effect_windows(mut windows: Vec<EffectWindow>) -> Vec<EffectWindow> {
    if windows.is_empty() {
        return windows;
    }
    windows.sort_by(|a, b| {
        a.start_secs
            .partial_cmp(&b.start_secs)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut merged = Vec::with_capacity(windows.len());
    let mut current = windows[0].clone();

    for w in windows.into_iter().skip(1) {
        if w.start_secs <= current.end_secs {
            current.end_secs = current.end_secs.max(w.end_secs);
        } else {
            merged.push(current);
            current = w;
        }
    }
    merged.push(current);
    merged
}

const MMSS: &str = "var m = Math.floor(v / 60); var s = Math.floor(v % 60); return m + ':' + (s < 10 ? '0' : '') + s;";

const SERIES_TOOLTIP: &str = "if (!params || !params.length) return '';\
    var t = params[0].value[0], s = Math.floor(t % 60);\
    var r = tipHead(Math.floor(t / 60) + ':' + (s < 10 ? '0' : '') + s);\
    params.forEach(function (p) {\
      var label = p.seriesName === 'Burst' ? p.seriesName : p.marker + p.seriesName;\
      r += tipRow(label, Math.round(p.value[1]).toLocaleString());\
    });\
    return r;";

const HP_TOOLTIP: &str = "if (!params || !params.length) return '';\
    var v = params[0].value, t = v[0], s = Math.floor(t % 60);\
    var r = tipHead(Math.floor(t / 60) + ':' + (s < 10 ? '0' : '') + s);\
    r += tipRow(params[0].marker + 'HP', v[1].toFixed(1) + '%');\
    r += tipRow('Health', Math.round(v[2]).toLocaleString() + ' / ' + Math.round(v[3]).toLocaleString());\
    params.forEach(function (p) {\
      if (p.seriesName === 'EHT') r += tipRow(p.marker + 'EHT', Math.round(p.value[1]).toLocaleString());\
    });\
    return r;";

/// One lane per effect, stacked up the chart. `data` is always set: an empty array clears previous highlights on merge
fn mark_area(effect_windows: &[(i64, EffectWindow, &str)], y_scale: f64) -> Value {
    let mut order: Vec<i64> = Vec::new();
    let mut grouped: std::collections::HashMap<i64, (Vec<EffectWindow>, &str)> = std::collections::HashMap::new();
    for (eid, window, color) in effect_windows {
        if !order.contains(eid) {
            order.push(*eid);
        }
        grouped
            .entry(*eid)
            .or_insert_with(|| (Vec::new(), *color))
            .0
            .push(window.clone());
    }
    let lane = y_scale / order.len().max(1) as f64;
    let mut regions = Vec::new();
    for (i, eid) in order.iter().enumerate() {
        if let Some((windows, color)) = grouped.remove(eid) {
            for w in merge_effect_windows(windows) {
                regions.push(json!([
                    { "xAxis": w.start_secs, "yAxis": (i + 1) as f64 * lane, "itemStyle": { "color": color } },
                    { "xAxis": w.end_secs, "yAxis": i as f64 * lane },
                ]));
            }
        }
    }
    json!({ "data": regions })
}

/// Merges only the markArea, leaving the expensive series data untouched
fn apply_effect_markareas(chart: &JsValue, effect_windows: &[(i64, EffectWindow, &str)], y_scale: f64) {
    let patch = json!({ "series": [{ "markArea": mark_area(effect_windows, y_scale) }] });
    if let Some(js) = json_to_js(&patch) {
        set_chart_option(chart, &js);
    }
}

/// Every second from `min_ms` on, 0 where no bucket landed, so averages stay continuous
fn dense(data: &[TimeSeriesPoint], min_ms: i64, buckets: usize) -> Vec<(f64, f64)> {
    let sparse: std::collections::HashMap<i64, f64> = data.iter().map(|p| (p.bucket_start_ms, p.total_value)).collect();
    (0..buckets)
        .map(|i| {
            let ms = min_ms + i as i64 * 1000;
            (ms as f64 / 1000.0, sparse.get(&ms).copied().unwrap_or(0.0))
        })
        .collect()
}

/// Average from the first point to each one
fn running_avg(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut sum = 0.0;
    points
        .iter()
        .enumerate()
        .map(|(i, &(t, v))| {
            sum += v;
            (t, (sum / (i + 1) as f64).round())
        })
        .collect()
}

/// The series color also drives the tooltip marker
fn line(name: &str, color: &str, width: f64, axis: u8, smooth: bool, data: Value) -> Value {
    json!({
        "type": "line", "name": name, "sampling": "lttb", "smooth": smooth, "symbol": "none",
        "yAxisIndex": axis, "color": color, "lineStyle": { "color": color, "width": width }, "data": data,
    })
}

fn filled(mut series: Value, color: &str) -> Value {
    series["areaStyle"] = json!({ "color": color, "opacity": AREA_OPACITY });
    series
}

fn y_axis(name: &str, position: &str, label_color: &str) -> Value {
    json!({
        "type": "value", "name": name, "position": position,
        "axisLabel": { "color": label_color }, "splitLine": { "show": false },
    })
}

/// Title, grid, time axis and axis tooltip shared by every chart; no hover highlighting
/// (top level only: ECharts ignores `triggerEmphasis` under `tooltip.axisPointer`)
fn chart_option(title: &str, (min_ms, max_ms): (i64, i64), y_axes: Value, mut series: Vec<Value>) -> Value {
    for s in &mut series {
        s["emphasis"] = json!({ "disabled": true });
    }
    json!({
        "title": { "text": title, "left": "center", "textStyle": { "color": css_var("--text-primary"), "fontSize": 12 } },
        "grid": { "left": 60, "right": 60, "top": 35, "bottom": 25 },
        "xAxis": {
            "type": "value", "min": min_ms as f64 / 1000.0, "max": max_ms as f64 / 1000.0,
            "axisLabel": { "color": css_var("--text-muted"), "hideOverlap": true },
            "splitLine": { "show": false },
        },
        "yAxis": y_axes,
        "tooltip": {
            "trigger": "axis",
            "backgroundColor": css_var("--bg-elevated"),
            "borderColor": css_var("--border-strong"),
            "textStyle": { "color": css_var("--text-primary") },
        },
        "axisPointer": { "triggerEmphasis": false },
        "series": series,
        "animation": false,
    })
}

fn span(data: impl Iterator<Item = i64> + Clone) -> (i64, i64) {
    (data.clone().min().unwrap_or(0), data.max().unwrap_or(0))
}

/// Burst (thin, filled, left axis) and its running average (right axis); `secondary` adds a second average
fn build_time_series_option(
    data: &[TimeSeriesPoint],
    secondary: Option<(&[TimeSeriesPoint], &str)>,
    title: &str,
    color: &str,
    effect_windows: &[(i64, EffectWindow, &str)],
) -> Value {
    let range = span(data.iter().map(|p| p.bucket_start_ms));
    let buckets = ((range.1 - range.0) / 1000 + 1) as usize;
    let burst = dense(data, range.0, buckets);
    let max_y = burst.iter().map(|p| p.1).fold(0.0_f64, f64::max);
    let mut burst_series = filled(line("Burst", color, 1.0, 0, false, json!(burst)), color);
    // Always set (even if empty) so ECharts clears previous highlights
    burst_series["markArea"] = mark_area(effect_windows, max_y);
    let mut series = vec![
        burst_series,
        line("Average", color, 2.5, 1, true, json!(running_avg(&burst))),
    ];
    if let Some((sec, sec_color)) = secondary {
        series.push(line(
            "Effective",
            sec_color,
            2.5,
            1,
            true,
            json!(running_avg(&dense(sec, range.0, buckets))),
        ));
    }
    let axes = json!([
        y_axis("Burst", "left", &css_var("--text-disabled")),
        y_axis(title, "right", color)
    ]);
    chart_option(title, range, axes, series)
}

/// Left axis HP% (0–100%), right EHT. Points carry [time_secs, hp_pct, current_hp, max_hp] for the tooltip
fn build_hp_chart_option(
    data: &[HpPoint],
    eht: Option<&[TimeSeriesPoint]>,
    effect_windows: &[(i64, EffectWindow, &str)],
) -> Value {
    let range = span(data.iter().map(|p| p.bucket_start_ms));
    let hp_color = css_var("--text-yellow");
    // Already forward-filled by the backend query
    let points: Vec<Value> = data
        .iter()
        .map(|p| {
            json!([
                p.bucket_start_ms as f64 / 1000.0,
                p.hp_pct,
                p.current_hp as f64,
                p.max_hp as f64
            ])
        })
        .collect();
    let mut hp = filled(line("HP%", &hp_color, 2.0, 0, true, json!(points)), &hp_color);
    hp["encode"] = json!({ "x": 0, "y": 1 });
    hp["markArea"] = mark_area(effect_windows, 100.0);
    let mut series = vec![hp];
    if let Some(eht) = eht {
        let eht_color = css_var("--metric-healing");
        let buckets = ((range.1 - range.0) / 1000 + 1) as usize;
        series.push(filled(
            line("EHT", &eht_color, 1.0, 1, false, json!(dense(eht, range.0, buckets))),
            &eht_color,
        ));
    }
    let mut left = y_axis("HP%", "left", &hp_color);
    left["min"] = json!(0);
    left["max"] = json!(100);
    let axes = json!([left, y_axis("EHT", "right", &css_var("--text-green"))]);
    chart_option("HP%", range, axes, series)
}

/// The JS option with its formatters and brush config
fn chart_js(option: &Value, tooltip: &str) -> Option<JsValue> {
    let js = json_to_js(option)?;
    set_js_fn(&js, &["xAxis", "axisLabel", "formatter"], "v", MMSS);
    set_js_fn(
        &js,
        &["tooltip", "formatter"],
        "params",
        &format!("{TOOLTIP_ROWS_JS}{tooltip}"),
    );
    apply_brush_config(js.unchecked_ref());
    Some(js)
}

// ─────────────────────────────────────────────────────────────────────────────
// Helper Functions
// ─────────────────────────────────────────────────────────────────────────────

// ─────────────────────────────────────────────────────────────────────────────
// Component
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Props, Clone, PartialEq)]
pub struct ChartsPanelProps {
    /// None = live
    pub encounter_idx: Option<u32>,
    pub duration_secs: f32,
    pub time_range: TimeRange,
    pub selected_source: WriteSignal<Option<String>>,
    /// Instance id when the selection is one NPC spawn among same-named copies
    pub selected_source_id: WriteSignal<Option<i64>>,
    #[props(default)]
    pub on_time_range_change: EventHandler<TimeRange>,
}

#[component]
pub fn ChartsPanel(props: ChartsPanelProps) -> Element {
    let european = crate::state::use_european();
    let mut time_range_signal = use_signal(|| props.time_range);

    let mut encounter_idx_signal = use_signal(|| props.encounter_idx);

    if *time_range_signal.read() != props.time_range {
        time_range_signal.set(props.time_range);
    }
    if *encounter_idx_signal.read() != props.encounter_idx {
        encounter_idx_signal.set(props.encounter_idx);
    }

    // Selector: the name, or `id:<n>` to pin one NPC spawn
    let selected_entity = use_memo(move || {
        let name = (props.selected_source)();
        let id = (props.selected_source_id)();
        name.map(|n| id.map_or(n, |id| format!("id:{id}")))
    });

    let mut show_dps = use_signal(|| true);
    let mut show_hps = use_signal(|| true);
    let mut show_dtps = use_signal(|| true);
    let mut show_hp = use_signal(|| true);

    let mut dps_data = use_signal(Vec::<TimeSeriesPoint>::new);
    let mut hps_data = use_signal(Vec::<TimeSeriesPoint>::new);
    let mut ehps_data = use_signal(Vec::<TimeSeriesPoint>::new);
    let mut dtps_data = use_signal(Vec::<TimeSeriesPoint>::new);
    let mut hp_data = use_signal(Vec::<HpPoint>::new);
    let mut eht_data = use_signal(Vec::<TimeSeriesPoint>::new);

    let mut active_effects = use_signal(Vec::<EffectChartData>::new);
    let mut passive_effects = use_signal(Vec::<EffectChartData>::new);
    let mut effect_sort_col = use_signal(EffectSort::default);
    let mut effect_sort_asc = use_signal(|| false);
    let mut selected_effects = use_signal(Vec::<(i64, &'static str)>::new);
    let mut effect_windows = use_signal(Vec::<(i64, EffectWindow, &'static str)>::new);
    // Source filter: "all", "self", "other_players", "npcs"
    let mut source_filter = use_signal(|| "all".to_string());

    let mut loading = use_signal(|| false);
    let mut effects_loading = use_signal(|| false);

    let mut load_epoch = use_signal(|| 0u32);

    let brush_selection: Signal<Option<(f64, f64)>> = use_signal(|| None);

    {
        let on_change = props.on_time_range_change;
        use_effect(move || {
            if let Some((start, end)) = *brush_selection.read() {
                // With an offset the x-axis already shows absolute combat-time seconds
                on_change.call(TimeRange {
                    start: start as f32,
                    end: end as f32,
                });
            }
        });
    }

    let bucket_ms: i64 = 1000;

    const EFFECT_COLORS: [&str; 6] = [
        "rgba(255, 200, 50, 0.35)",
        "rgba(100, 200, 255, 0.35)",
        "rgba(255, 100, 150, 0.35)",
        "rgba(150, 255, 100, 0.35)",
        "rgba(200, 150, 255, 0.35)",
        "rgba(255, 180, 100, 0.35)",
    ];

    use_effect(move || {
        let idx = encounter_idx_signal();
        let tr = *time_range_signal.read();
        let entity = selected_entity.read().clone();

        let Some(entity) = entity else { return };

        let current_gen = *load_epoch.peek() + 1;
        load_epoch.set(current_gen);

        spawn(async move {
            if idx.is_some() {
                loading.set(true);
            }

            let tr_opt = if tr.start == 0.0 && tr.end == 0.0 {
                None
            } else {
                Some(&tr)
            };

            // One query returns every series; writing them with no .await in
            // between lets Dioxus coalesce them into a single chart redraw
            let series = api::query_entity_time_series(idx, bucket_ms, Some(&entity), tr_opt).await;

            if *load_epoch.read() != current_gen {
                return;
            }
            if let Some(series) = series {
                dps_data.set(series.dps);
                hps_data.set(series.hps);
                ehps_data.set(series.ehps);
                dtps_data.set(series.dtps);
                eht_data.set(series.eht);
                hp_data.set(series.hp);
            }

            loading.set(false);
        });
    });

    use_effect(move || {
        let idx = encounter_idx_signal();
        let duration = props.duration_secs;
        let tr = *time_range_signal.read();
        let entity = selected_entity.read().clone();
        let sf = source_filter.read().clone();

        let Some(entity) = entity else { return };

        // The previous rows stay up (dimmed) until the new ones land, so the table
        // doesn't blink empty. Historical only: live refreshes would make it flicker
        effects_loading.set(idx.is_some());
        selected_effects.set(Vec::new());
        effect_windows.set(Vec::new());

        spawn(async move {
            let tr_opt = if tr.start == 0.0 && tr.end == 0.0 {
                None
            } else {
                Some(&tr)
            };
            let sf_opt = if sf == "all" { None } else { Some(sf.as_str()) };

            let data = api::query_effect_uptime(idx, Some(&entity), tr_opt, duration, sf_opt).await;
            let (active, passive): (Vec<_>, Vec<_>) = data.unwrap_or_default().into_iter().partition(|e| e.is_active);
            active_effects.set(active);
            passive_effects.set(passive);
            effects_loading.set(false);
        });
    });

    use_effect(move || {
        let idx = encounter_idx_signal();
        let duration = props.duration_secs;
        let tr = *time_range_signal.read();
        let effects = selected_effects.read().clone();
        let entity = selected_entity.read().clone();
        let sf = source_filter.read().clone();

        if effects.is_empty() {
            effect_windows.set(Vec::new());
        } else {
            spawn(async move {
                let tr_opt = if tr.start == 0.0 && tr.end == 0.0 {
                    None
                } else {
                    Some(&tr)
                };
                let sf_opt = if sf == "all" { None } else { Some(sf.as_str()) };
                let mut all_windows = Vec::new();
                for (eid, color) in effects {
                    if let Some(windows) =
                        api::query_effect_windows(idx, eid, entity.as_deref(), tr_opt, duration, sf_opt).await
                    {
                        for w in windows {
                            all_windows.push((eid, w, color));
                        }
                    }
                }
                effect_windows.set(all_windows);
            });
        }
    });

    let active_theme = try_use_context::<ActiveTheme>();
    use_effect(move || {
        // Colors resolve from CSS when the options are built: redraw when the theme flips
        if let Some(ActiveTheme(t)) = active_theme {
            t.read();
        }
        let show_dps_val = *show_dps.read();
        let show_hps_val = *show_hps.read();
        let show_dtps_val = *show_dtps.read();
        let show_hp_val = *show_hp.read();
        let dps = dps_data.read().clone();
        let hps = hps_data.read().clone();
        let ehps = ehps_data.read().clone();
        let dtps = dtps_data.read().clone();
        let eht = eht_data.read().clone();
        let hp = hp_data.read().clone();
        // peek (not read): effect-window changes are applied by a separate, cheap
        // markArea-only effect below, so they must NOT re-trigger this full rebuild.
        // Using current windows here keeps the build correct if they loaded first.
        let windows = effect_windows.peek().clone();

        if !show_dps_val {
            dispose_chart("chart-dps");
        }
        if !show_hps_val {
            dispose_chart("chart-hps");
        }
        if !show_dtps_val {
            dispose_chart("chart-dtps");
        }
        if !show_hp_val {
            dispose_chart("chart-hp");
        }

        let mut charts: Vec<(&str, Value, &str)> = Vec::new();
        if show_dps_val && !dps.is_empty() {
            let option = build_time_series_option(&dps, None, "DPS", &css_var("--metric-damage"), &windows);
            charts.push(("chart-dps", option, SERIES_TOOLTIP));
        }
        if show_hps_val && !hps.is_empty() {
            let effective = css_var("--metric-effective-healing");
            let secondary = (!ehps.is_empty()).then_some((ehps.as_slice(), effective.as_str()));
            let option = build_time_series_option(&hps, secondary, "HPS", &css_var("--metric-healing"), &windows);
            charts.push(("chart-hps", option, SERIES_TOOLTIP));
        }
        if show_dtps_val && !dtps.is_empty() {
            let option = build_time_series_option(&dtps, None, "DTPS", &css_var("--metric-taken"), &windows);
            charts.push(("chart-dtps", option, SERIES_TOOLTIP));
        }
        if show_hp_val && !hp.is_empty() {
            let eht_ref = (!eht.is_empty()).then_some(eht.as_slice());
            charts.push(("chart-hp", build_hp_chart_option(&hp, eht_ref, &windows), HP_TOOLTIP));
        }
        let draw = move |brushable: bool| {
            for (id, option, tooltip) in &charts {
                if let (Some(chart), Some(js)) = (init_chart(id), chart_js(option, tooltip)) {
                    set_chart_option(&chart, &js);
                    if brushable {
                        register_brush_handler(&chart, brush_selection);
                        activate_brush(&chart);
                    }
                }
            }
        };

        if encounter_idx_signal().is_none() {
            // Live: in place; re-registering brush handlers would leak closures and flash the cursor
            draw(false);
        } else {
            // Historical: two rAFs for layout/paint replace a fixed 150ms sleep
            spawn(async move {
                next_animation_frame().await;
                next_animation_frame().await;
                draw(true);
            });
        }
    });

    // markArea-only merge on window changes, instead of a full 4-chart rebuild
    use_effect(move || {
        let windows = effect_windows.read().clone();
        let show_dps_val = *show_dps.read();
        let show_hps_val = *show_hps.read();
        let show_dtps_val = *show_dtps.read();
        let show_hp_val = *show_hp.read();

        spawn(async move {
            next_animation_frame().await;
            next_animation_frame().await;

            let max_of = |d: &[TimeSeriesPoint]| d.iter().map(|p| p.total_value).fold(0.0_f64, f64::max);
            if show_dps_val && let Some(chart) = get_chart("chart-dps") {
                apply_effect_markareas(&chart, &windows, max_of(&dps_data.peek()));
            }
            if show_hps_val && let Some(chart) = get_chart("chart-hps") {
                apply_effect_markareas(&chart, &windows, max_of(&hps_data.peek()));
            }
            if show_dtps_val && let Some(chart) = get_chart("chart-dtps") {
                apply_effect_markareas(&chart, &windows, max_of(&dtps_data.peek()));
            }
            if show_hp_val && let Some(chart) = get_chart("chart-hp") {
                apply_effect_markareas(&chart, &windows, 100.0);
            }
        });
    });

    use_drop(move || {
        dispose_chart("chart-dps");
        dispose_chart("chart-hps");
        dispose_chart("chart-dtps");
        dispose_chart("chart-hp");
    });

    let current_effects = selected_effects.read().clone();
    let sorted_effects = {
        let active = active_effects.read();
        let passive = passive_effects.read();
        let defensive = DEFENSIVE_ONLY();
        let mut all: Vec<EffectChartData> = active
            .iter()
            .chain(passive.iter())
            .filter(|e| !defensive || e.is_defensive)
            .cloned()
            .collect();
        // Named per the naming preference before sorting, so the order follows what is shown
        for e in &mut all {
            e.effect_name = display_name(e.effect_id, &e.effect_name).into_owned();
        }
        let col = *effect_sort_col.read();
        let asc = *effect_sort_asc.read();
        all.sort_by(|a, b| {
            let ord = match col {
                EffectSort::Name => a.effect_name.cmp(&b.effect_name),
                EffectSort::Applications => a.count.cmp(&b.count),
                EffectSort::Uptime => a.total_duration_secs.total_cmp(&b.total_duration_secs),
                EffectSort::Pct => a.uptime_pct.total_cmp(&b.uptime_pct),
            };
            if asc { ord } else { ord.reverse() }
        });
        all
    };

    let is_live = props.encounter_idx.is_none();
    let dps_empty = dps_data.read().is_empty();
    let hps_empty = hps_data.read().is_empty();
    let dtps_empty = dtps_data.read().is_empty();
    let hp_empty = hp_data.read().is_empty();

    let current_sf = source_filter.read().clone();

    rsx! {
        div { class: "charts-layout",
            div { class: "charts-column",
                div { class: "chart-toggles",
                    label {
                        input {
                            r#type: "checkbox",
                            checked: *show_dps.read(),
                            onchange: move |e| show_dps.set(e.checked())
                        }
                        span { class: "toggle-dps", "DPS" }
                    }
                    label {
                        input {
                            r#type: "checkbox",
                            checked: *show_hps.read(),
                            onchange: move |e| show_hps.set(e.checked())
                        }
                        span { class: "toggle-hps", "HPS" }
                    }
                    label {
                        input {
                            r#type: "checkbox",
                            checked: *show_dtps.read(),
                            onchange: move |e| show_dtps.set(e.checked())
                        }
                        span { class: "toggle-dtps", "DTPS" }
                    }
                    label {
                        input {
                            r#type: "checkbox",
                            checked: *show_hp.read(),
                            onchange: move |e| show_hp.set(e.checked())
                        }
                        span { class: "toggle-hp", "HP%" }
                    }
                }
                div { class: "charts-area",
                    {
                        let loading_now = *loading.read();
                        let slots = [
                            ("chart-dps", *show_dps.read(), dps_empty, "No damage dealt in fight"),
                            ("chart-hps", *show_hps.read(), hps_empty, "No healing in fight"),
                            ("chart-dtps", *show_dtps.read(), dtps_empty, "No damage taken in fight"),
                            ("chart-hp", *show_hp.read(), hp_empty, "No HP data in fight"),
                        ];
                        rsx! {
                            for (id, shown, empty, msg) in slots {
                                if shown {
                                    if empty && !loading_now && !is_live {
                                        div { key: "{id}", class: "chart-empty", "{msg}" }
                                    } else {
                                        div { key: "{id}", class: if loading_now { "chart-slot stale" } else { "chart-slot" },
                                            div { id: "{id}", class: "chart-container" }
                                            if loading_now {
                                                div { class: "charts-loading", i { class: "fa-solid fa-spinner fa-spin" } }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            div { class: "effects-panel",
                Segmented {
                    class: "seg-fill effects-source-filter",
                    value: SOURCE_FILTERS.iter().map(|o| o.0).find(|v| *v == current_sf).unwrap_or("all"),
                    options: SOURCE_FILTERS.to_vec(),
                    on_change: move |v: &str| source_filter.set(v.to_string()),
                }

                div { class: "effects-section",
                    h4 { class: "flex items-center",
                        "Effects"
                        AbilityNamingPills {}
                        DefensivePill { compact: true }
                    }
                    if sorted_effects.is_empty() && effects_loading() {
                        div { class: "effects-loading", i { class: "fa-solid fa-spinner fa-spin" } }
                    } else if sorted_effects.is_empty() {
                        div { class: "effects-empty", "No effects" }
                    } else {
                        div { class: if effects_loading() { "effect-table-wrapper stale" } else { "effect-table-wrapper" },
                            table { class: "effect-table",
                                thead {
                                    {
                                        let cur = *effect_sort_col.read();
                                        let asc = *effect_sort_asc.read();
                                        let arrow = |col: EffectSort| -> &'static str {
                                            if cur == col { if asc { " \u{25B2}" } else { " \u{25BC}" } } else { "" }
                                        };
                                        let sort_click = move |col: EffectSort| {
                                            move |_: MouseEvent| {
                                                if *effect_sort_col.read() == col {
                                                    let was_asc = *effect_sort_asc.peek();
                                                    effect_sort_asc.set(!was_asc);
                                                } else {
                                                    effect_sort_col.set(col);
                                                    effect_sort_asc.set(col == EffectSort::Name);
                                                }
                                            }
                                        };
                                        rsx! {
                                            tr {
                                                th { class: "sortable", onclick: sort_click(EffectSort::Name), "Effect{arrow(EffectSort::Name)}" }
                                                th { class: "num sortable col-apps", title: "Applications", onclick: sort_click(EffectSort::Applications), "Apps{arrow(EffectSort::Applications)}" }
                                                th { class: "num sortable col-uptime", onclick: sort_click(EffectSort::Uptime), "Uptime{arrow(EffectSort::Uptime)}" }
                                                th { class: "num sortable col-pct", onclick: sort_click(EffectSort::Pct), "%{arrow(EffectSort::Pct)}" }
                                            }
                                        }
                                    }
                                }
                                tbody {
                                    for effect in sorted_effects.iter() {
                                        {
                                            let eid = effect.effect_id;
                                            let icon_id = effect.ability_id.unwrap_or(effect.effect_id);
                                            let selected_color = current_effects.iter().find(|(id, _)| *id == eid).map(|(_, c)| *c);
                                            let is_selected = selected_color.is_some();
                                            rsx! {
                                                tr {
                                                    class: if is_selected { "selected" } else { "" },
                                                    style: if let Some(c) = selected_color { format!("--effect-color: {c};") } else { String::new() },
                                                    onclick: move |_| {
                                                        let mut effects = selected_effects.read().clone();
                                                        if let Some(pos) = effects.iter().position(|(id, _)| *id == eid) {
                                                            effects.remove(pos);
                                                        } else {
                                                            let next_color = EFFECT_COLORS[effects.len() % EFFECT_COLORS.len()];
                                                            effects.push((eid, next_color));
                                                        }
                                                        selected_effects.set(effects);
                                                    },
                                                    td { title: "{effect.effect_name}",
                                                        div { class: "effect-name-inner",
                                                            AbilityIcon { key: "{icon_id}", ability_id: display_id(icon_id), size: 16 }
                                                            if effect.effect_name.is_empty() {
                                                                span { class: "effect-id-fallback", "{eid}" }
                                                            } else {
                                                                span { class: "effect-name-text", "{effect.effect_name}" }
                                                            }
                                                        }
                                                    }
                                                    td { class: "num", "{effect.count}" }
                                                    td { class: "num", "{formatting::format_duration_f32(effect.total_duration_secs)}" }
                                                    td { class: "num", "{formatting::format_pct_f32(effect.uptime_pct, european)}" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
