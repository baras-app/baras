use dioxus::prelude::*;
use serde_json::{Value, json};

use crate::api::{self, AbilityUsageRow, EncounterTimeline, TimeRange};
use crate::components::ability_icon::AbilityIcon;
use crate::components::ability_naming::{AbilityNamingPills, DEFENSIVE_ONLY, DefensivePill};
use crate::components::echarts::{TOOLTIP_ROWS_JS, set_js_fn, use_echart};
use crate::components::id_menu::{IdContextMenu, IdMenu};
use crate::components::mirror_names::{display_id, display_name};
use crate::types::{SortDirection, UsageSortColumn};
use crate::utils::css_var;
use baras_types::formatting;

// ─────────────────────────────────────────────────────────────────────────────
// Ability Usage Tab
// ─────────────────────────────────────────────────────────────────────────────

/// Theme tokens (palette in styles.css, darker in light mode)
const USAGE_COLORS: [&str; 6] = [
    "--usage-1",
    "--usage-2",
    "--usage-3",
    "--usage-4",
    "--usage-5",
    "--usage-6",
];

fn format_secs(secs: f32, european: bool) -> String {
    formatting::format_decimal(secs, 3, european)
}

fn sort_usage_rows(rows: &mut [AbilityUsageRow], column: UsageSortColumn, direction: SortDirection) {
    let cmp = |a: &AbilityUsageRow, b: &AbilityUsageRow| -> std::cmp::Ordering {
        let ord = match column {
            UsageSortColumn::Ability => a.ability_name.to_lowercase().cmp(&b.ability_name.to_lowercase()),
            UsageSortColumn::CastCount => a.cast_count.cmp(&b.cast_count),
            UsageSortColumn::FirstCast => a
                .first_cast_secs
                .partial_cmp(&b.first_cast_secs)
                .unwrap_or(std::cmp::Ordering::Equal),
            UsageSortColumn::LastCast => a
                .last_cast_secs
                .partial_cmp(&b.last_cast_secs)
                .unwrap_or(std::cmp::Ordering::Equal),
            UsageSortColumn::AvgTime => a
                .avg_time_between
                .partial_cmp(&b.avg_time_between)
                .unwrap_or(std::cmp::Ordering::Equal),
            UsageSortColumn::MedianTime => a
                .median_time_between
                .partial_cmp(&b.median_time_between)
                .unwrap_or(std::cmp::Ordering::Equal),
            UsageSortColumn::MinTime => a
                .min_time_between
                .partial_cmp(&b.min_time_between)
                .unwrap_or(std::cmp::Ordering::Equal),
            UsageSortColumn::MaxTime => a
                .max_time_between
                .partial_cmp(&b.max_time_between)
                .unwrap_or(std::cmp::Ordering::Equal),
        };
        match direction {
            SortDirection::Asc => ord,
            SortDirection::Desc => ord.reverse(),
        }
    };
    rows.sort_by(cmp);
}

const USAGE_TOOLTIP: &str = "var v = p.value[0]; var ms = Math.round(v * 1000); var m = Math.floor(ms / 60000); \
    var rem = ms % 60000; var s = Math.floor(rem / 1000); var frac = rem % 1000; \
    var pad = s < 10 ? '0' : ''; var msPad = frac < 100 ? (frac < 10 ? '00' : '0') : ''; \
    return esc(p.seriesName) + ' at ' + m + ':' + pad + s + '.' + msPad + frac;";

const MMSS: &str = "var m = Math.floor(v / 60); var s = Math.floor(v % 60); return m + ':' + (s < 10 ? '0' : '') + s;";

/// The x-axis spans the full encounter (`duration_secs`) whenever abilities were cast
fn build_usage_timeline_option(rows: &[AbilityUsageRow], selected: &[(i64, &str)], duration_secs: f32) -> Value {
    // Reversed so the first selected is on top
    let mut categories = Vec::new();
    let mut series = Vec::new();
    for (ability_id, color) in selected.iter().rev() {
        let Some(row) = rows.iter().find(|r| r.ability_id == *ability_id) else {
            continue;
        };
        let cat = categories.len();
        categories.push(row.ability_name.clone());
        let color = css_var(color);
        series.push(json!({
            "type": "line", "symbol": "none", "silent": true, "legendHoverLink": false,
            "data": [[0.0, cat], [duration_secs, cat]],
            "lineStyle": { "color": color, "opacity": 0.3, "width": 1 },
        }));
        series.push(json!({
            "name": row.ability_name, "type": "scatter", "symbolSize": 8,
            "data": row.timestamps.iter().map(|&t| json!([t, cat])).collect::<Vec<_>>(),
            "itemStyle": { "color": color },
        }));
    }
    json!({
        "animation": false,
        "tooltip": {
            "trigger": "item",
            "backgroundColor": css_var("--bg-elevated"),
            "borderColor": css_var("--border-light"),
            "textStyle": { "color": css_var("--text-secondary"), "fontSize": 12 },
        },
        "grid": { "left": 20, "right": 20, "top": 10, "bottom": 30, "containLabel": true },
        "xAxis": {
            "type": "value", "min": 0, "max": duration_secs,
            "axisLabel": { "color": css_var("--text-tertiary"), "fontSize": 11 },
            "axisLine": { "lineStyle": { "color": css_var("--border-medium") } },
            "splitLine": { "lineStyle": { "color": css_var("--border-subtle") } },
        },
        // No splitLines: the per-ability track lines separate the rows
        "yAxis": {
            "type": "category", "data": categories,
            "axisLabel": { "color": css_var("--text-secondary"), "fontSize": 11 },
            "axisLine": { "show": false }, "axisTick": { "show": false }, "splitLine": { "show": false },
        },
        "series": series,
    })
}

/// A component, not a function: its hooks get their own scope and are never conditionally registered in the parent
#[component]
pub(super) fn UsageTab(
    selected_encounter: Signal<Option<u32>>,
    selected_source: WriteSignal<Option<String>>,
    time_range: WriteSignal<TimeRange>,
    usage_sort_column: WriteSignal<UsageSortColumn>,
    usage_sort_direction: WriteSignal<SortDirection>,
    selected_abilities: Signal<Vec<(i64, &'static str)>>,
    timeline: Signal<Option<EncounterTimeline>>,
) -> Element {
    let european = crate::state::use_european();
    let mut usage_sort_column = usage_sort_column;
    let mut usage_sort_direction = usage_sort_direction;
    let mut selected_abilities = selected_abilities;
    let usage_data = use_resource(move || {
        let enc = *selected_encounter.read();
        let src = selected_source.read().clone();
        let tr = *time_range.read();
        async move {
            let source = src?;
            let tr_opt = if tr.start != 0.0 || tr.end != 0.0 {
                Some(tr)
            } else {
                None
            };
            api::query_ability_usage(&source, enc, tr_opt.as_ref()).await
        }
    });

    let sort_col = *usage_sort_column.read();
    let sort_dir = *usage_sort_direction.read();

    let mut on_sort = move |col: UsageSortColumn| {
        if *usage_sort_column.read() == col {
            let dir = *usage_sort_direction.read();
            usage_sort_direction.set(match dir {
                SortDirection::Asc => SortDirection::Desc,
                SortDirection::Desc => SortDirection::Asc,
            });
        } else {
            usage_sort_column.set(col);
            usage_sort_direction.set(SortDirection::Desc);
        }
    };

    let sort_indicator = move |col: UsageSortColumn| -> &'static str {
        if sort_col == col {
            match sort_dir {
                SortDirection::Asc => " \u{25B2}",
                SortDirection::Desc => " \u{25BC}",
            }
        } else {
            ""
        }
    };

    let mut sorted_rows = use_signal(Vec::<AbilityUsageRow>::new);
    let usage_read = usage_data.read();
    let usage_loading = usage_read.is_none();
    let rows: Vec<AbilityUsageRow> = match &*usage_read {
        Some(Some(data)) => {
            let defensive = DEFENSIVE_ONLY();
            let mut sorted: Vec<AbilityUsageRow> =
                data.iter().filter(|r| !defensive || r.is_defensive).cloned().collect();
            for r in &mut sorted {
                r.ability_name = display_name(r.ability_id, &r.ability_name).into_owned();
            }
            sort_usage_rows(&mut sorted, sort_col, sort_dir);
            sorted
        }
        _ => Vec::new(),
    };
    if *sorted_rows.peek() != rows {
        sorted_rows.set(rows.clone());
    }

    let current_selected = selected_abilities.read().clone();

    let num_selected = current_selected.len();

    use_echart(
        "usage-timeline-chart",
        move || {
            let sel = selected_abilities.read();
            let rows = sorted_rows.read();
            if sel.is_empty() || rows.is_empty() {
                return None;
            }
            let tr = *time_range.read();
            let dur = if tr.start != 0.0 || tr.end != 0.0 {
                tr.end
            } else {
                timeline.read().as_ref().map(|t| t.duration_secs).unwrap_or(1.0)
            };
            Some(build_usage_timeline_option(&rows, &sel, dur))
        },
        |_, js, _| {
            set_js_fn(
                js,
                &["tooltip", "formatter"],
                "p",
                &format!("{TOOLTIP_ROWS_JS}{USAGE_TOOLTIP}"),
            );
            set_js_fn(js, &["xAxis", "axisLabel", "formatter"], "v", MMSS);
        },
    );

    let eu = european;
    let mut id_menu = use_signal(|| None::<IdMenu>);

    rsx! {
        IdContextMenu { menu: id_menu }
        div { class: "ability-header",
            AbilityNamingPills {}
            DefensivePill {}
        }
        div { class: "usage-table-container",
            table { class: "usage-table effect-table",
                thead {
                    tr {
                        th {
                            class: "ability-name-cell sortable",
                            onclick: move |_| on_sort(UsageSortColumn::Ability),
                            "Action{sort_indicator(UsageSortColumn::Ability)}"
                        }
                        th {
                            class: "num sortable",
                            onclick: move |_| on_sort(UsageSortColumn::CastCount),
                            "Usages{sort_indicator(UsageSortColumn::CastCount)}"
                        }
                        th {
                            class: "num sortable",
                            onclick: move |_| on_sort(UsageSortColumn::FirstCast),
                            "First Usage{sort_indicator(UsageSortColumn::FirstCast)}"
                        }
                        th {
                            class: "num sortable",
                            onclick: move |_| on_sort(UsageSortColumn::LastCast),
                            "Last Usage{sort_indicator(UsageSortColumn::LastCast)}"
                        }
                        th {
                            class: "num sortable",
                            onclick: move |_| on_sort(UsageSortColumn::AvgTime),
                            "Avg Time{sort_indicator(UsageSortColumn::AvgTime)}"
                        }
                        th {
                            class: "num sortable",
                            onclick: move |_| on_sort(UsageSortColumn::MedianTime),
                            "Median{sort_indicator(UsageSortColumn::MedianTime)}"
                        }
                        th {
                            class: "num sortable",
                            onclick: move |_| on_sort(UsageSortColumn::MinTime),
                            "Min Time{sort_indicator(UsageSortColumn::MinTime)}"
                        }
                        th {
                            class: "num sortable",
                            onclick: move |_| on_sort(UsageSortColumn::MaxTime),
                            "Max Time{sort_indicator(UsageSortColumn::MaxTime)}"
                        }
                    }
                }
                tbody {
                    if rows.is_empty() && !usage_loading {
                        tr {
                            td { colspan: "8", class: "empty-message",
                                if selected_source.read().is_some() {
                                    "No abilities used in this range."
                                } else {
                                    "Select a player from the sidebar to see their ability usage."
                                }
                            }
                        }
                    } else {
                        for row in rows.iter() {
                            {
                            let aid = row.ability_id;
                            let selected_color = current_selected.iter().find(|(id, _)| *id == aid).map(|(_, c)| *c);
                            let is_selected = selected_color.is_some();
                            let style = if let Some(c) = selected_color {
                                format!("--effect-color: var({c});")
                            } else {
                                String::new()
                            };
                            rsx! {
                                tr { key: "{aid}",
                                    class: if is_selected { "selected" } else { "" },
                                    style: "{style}",
                                    onclick: move |_| {
                                        let mut sel = selected_abilities.read().clone();
                                        if let Some(pos) = sel.iter().position(|(id, _)| *id == aid) {
                                            sel.remove(pos);
                                        } else {
                                            let next_color = USAGE_COLORS[sel.len() % USAGE_COLORS.len()];
                                            sel.push((aid, next_color));
                                        }
                                        selected_abilities.set(sel);
                                    },
                                    oncontextmenu: move |e| id_menu.set(IdMenu::at(&e, [("Copy Ability ID", aid)])),
                                    td { class: "ability-name-cell",
                                        span { class: "ability-name-inner",
                                            AbilityIcon { ability_id: display_id(row.ability_id) }
                                            span { class: "ability-name-text", "{row.ability_name}" }
                                            span { class: "ability-id-muted", " ({row.ability_id})" }
                                        }
                                    }
                                    td { class: "num", "{row.cast_count}" }
                                    td { class: "num", "{formatting::format_duration_ms(row.first_cast_secs)}" }
                                    td { class: "num", "{formatting::format_duration_ms(row.last_cast_secs)}" }
                                    if row.cast_count >= 2 {
                                        td { class: "num", "{format_secs(row.avg_time_between, eu)}" }
                                        td { class: "num", "{format_secs(row.median_time_between, eu)}" }
                                        td { class: "num", "{format_secs(row.min_time_between, eu)}" }
                                        td { class: "num", "{format_secs(row.max_time_between, eu)}" }
                                    } else {
                                        td { class: "num muted", "-" }
                                        td { class: "num muted", "-" }
                                        td { class: "num muted", "-" }
                                        td { class: "num muted", "-" }
                                    }
                                }
                            }
                            }
                        }
                    }
                }
            }
        }

        // Only once the table has data, to avoid layout shift
        if !rows.is_empty() {
            div { class: "usage-timeline-container",
                if num_selected == 0 {
                    div { class: "usage-timeline-hint",
                        i { class: "fa-solid fa-chart-line" }
                        " Click on abilities above to visualize their cast timeline"
                    }
                }
                {
                    let chart_height = if num_selected == 0 { 0 } else { (num_selected * 40 + 60).max(120) };
                    rsx! {
                        div {
                            id: "usage-timeline-chart",
                            class: "usage-timeline-chart",
                            style: if num_selected == 0 { "height: 0px; overflow: hidden;".to_string() } else { format!("height: {chart_height}px;") },
                        }
                    }
                }
            }
        }
    }
}
