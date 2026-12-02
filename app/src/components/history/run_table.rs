//! A sortable table of operation runs: one area's runs, or the newest across
//! all of them. Times are set against the clears summary's median and best.

use dioxus::prelude::*;

use baras_types::history::RunSummary;

use super::clears::{OpClears, tier_of, timing_of};
use super::heatmap::{MONTHS, WEEKDAYS, civil, day_of, today, weekday};
use super::operations::{RunKey, key_of, tier_class, tier_label};
use super::overview::short_ts;
use super::run_detail::fmt_secs;
use crate::components::class_icons::{get_class_icon, get_role_icon};

/// Column the run table is sorted by
#[derive(Clone, Copy, PartialEq)]
enum RunSort {
    Date,
    Result,
    Pulls,
    Deaths,
    Time,
}

enum Row<'a> {
    Day(i64),
    Run(&'a RunSummary),
}

/// "Fri Nov 27", with the year when it is not this one
pub(super) fn day_label(day: i64) -> String {
    let (y, m, d) = civil(day);
    let wd = WEEKDAYS[weekday(day) as usize];
    let mon = MONTHS[m as usize - 1];
    if y == civil(today()).0 {
        format!("{wd} {mon} {d}")
    } else {
        format!("{wd} {mon} {d}, {y}")
    }
}

/// `show_operation` names each row's operation; a row opens the run's recap.
/// Sorted by date, those newest runs are split by day.
#[component]
pub(super) fn RunTable(
    operation: String,
    runs: Vec<RunSummary>,
    /// The clears summary, for each run's median and best
    clears: Vec<OpClears>,
    on_pick: EventHandler<RunKey>,
    #[props(default)] show_operation: bool,
) -> Element {
    let mut sort = use_signal(|| (RunSort::Date, true));
    let (key, desc) = *sort.read();
    let mut rows: Vec<&RunSummary> = runs.iter().collect();
    rows.sort_by(|a, b| {
        let ord = match key {
            RunSort::Date => a.start_ms.cmp(&b.start_ms),
            RunSort::Result => (a.cleared, a.kills).cmp(&(b.cleared, b.kills)),
            RunSort::Pulls => a.pulls.cmp(&b.pulls),
            RunSort::Deaths => a.deaths.cmp(&b.deaths),
            RunSort::Time => a.timer.elapsed_secs.cmp(&b.timer.elapsed_secs),
        };
        if desc { ord.reverse() } else { ord }
    });
    let mut on_sort = move |k: RunSort| sort.set(if key == k { (k, !desc) } else { (k, true) });
    let sort_class = move |k: RunSort| match (key == k, desc) {
        (false, _) => "sortable-header",
        (true, true) => "sortable-header sorted desc",
        (true, false) => "sortable-header sorted asc",
    };
    // Only the newest runs across operations split by day: one operation's
    // runs rarely share a day, so there a divider would double every row
    let by_day = show_operation && key == RunSort::Date;
    let cols = 8 + usize::from(show_operation);
    // A day divider before each date's first run when sorted by date
    let mut items: Vec<Row> = Vec::with_capacity(rows.len());
    let mut last_day = None;
    for r in rows {
        let day = day_of(&r.started);
        if by_day
            && day != last_day
            && let Some(d) = day
        {
            items.push(Row::Day(d));
        }
        last_day = day;
        items.push(Row::Run(r));
    }
    rsx! {
        div { class: "pull-history-header",
            div { class: "pull-history-title",
                h3 { "{operation}" }
                if !show_operation {
                    span { class: "pull-history-operation", if runs.len() == 1 { "1 run ·" } else { "{runs.len()} runs ·" } }
                }
                span { class: "pull-history-operation", "Click a row to view its details" }
            }
        }
        div { class: "pull-history-table-wrap",
            table { class: "pull-history-table",
                thead {
                    tr {
                        th { class: sort_class(RunSort::Date), onclick: move |_| on_sort(RunSort::Date), "Date" }
                        if show_operation {
                            th { "Operation" }
                        }
                        th { "Character" }
                        th { "Difficulty" }
                        th { class: sort_class(RunSort::Result), onclick: move |_| on_sort(RunSort::Result), "Result" }
                        th { class: sort_class(RunSort::Pulls), onclick: move |_| on_sort(RunSort::Pulls), "Pulls" }
                        th { class: sort_class(RunSort::Deaths), onclick: move |_| on_sort(RunSort::Deaths), "Deaths" }
                        th {
                            class: sort_class(RunSort::Time),
                            title: "Cleared runs show the difference from the median clear",
                            onclick: move |_| on_sort(RunSort::Time),
                            "Time"
                        }
                        th { "Tags" }
                    }
                }
                tbody {
                    for item in items {
                        match item {
                            Row::Day(d) => rsx! {
                                tr { key: "day:{d}", class: "run-day",
                                    td { colspan: "{cols}", {day_label(d)} }
                                }
                            },
                            Row::Run(r) => {
                            let pick = key_of(r);
                            let tier = tier_of(&clears, r).filter(|_| r.cleared);
                            let timing = timing_of(r);
                            let is_best = tier.and_then(|t| t.best.as_ref()).is_some_and(|b| b.key == pick);
                            // Only against a median clocked the same way
                            let delta = tier
                                .and_then(|t| t.median)
                                .filter(|m| m.approx == timing.approx)
                                .map(|m| timing.secs - m.secs);
                            rsx! {
                                tr {
                                    key: "{r.filename}:{r.start_ms}",
                                    class: if r.hidden { "run-row pull-hidden" } else { "run-row" },
                                    onclick: move |_| on_pick.call(pick.clone()),
                                    td {
                                        if by_day {
                                            {crate::display::clock_iso(crate::display::clock_12h(), &r.started, false)}
                                        } else {
                                            {short_ts(&r.started)}
                                        }
                                    }
                                    if show_operation {
                                        td { "{r.operation}" }
                                    }
                                    td {
                                        span { class: "pull-discipline", title: "{r.discipline.clone().unwrap_or_default()}",
                                            if let Some(icon) = r.role_icon.as_deref().and_then(get_role_icon) {
                                                img { class: "role-icon", src: *icon, alt: "" }
                                            }
                                            if let Some(icon) = r.discipline_icon.as_deref().and_then(get_class_icon) {
                                                img { class: "discipline-icon", src: *icon, alt: "" }
                                            }
                                            "{r.character}"
                                        }
                                    }
                                    td { span { class: "{tier_class(&r.tier)}", {tier_label(&r.tier, r.group_size, &r.difficulty)} } }
                                    td {
                                        if r.cleared {
                                            span { class: "run-badge cleared", title: "Every boss killed", i { class: "fa-solid fa-check" } " Clear" }
                                        } else if r.bosses_total > 0 {
                                            "{r.kills}/{r.bosses_total}"
                                        } else {
                                            "{r.kills} kills"
                                        }
                                    }
                                    td { class: "num", "{r.pulls}" }
                                    td { class: "num", "{r.deaths}" }
                                    td { class: "run-time-cell",
                                        span {
                                            class: if r.timer.achieved == Some(true) { "run-time ok" } else { "run-time" },
                                            title: if r.timer.achieved == Some(true) { "Timed run achieved" } else if r.cleared { "Time to the final kill" } else { "Time to the last pull" },
                                            {fmt_secs(r.timer.elapsed_secs)}
                                        }
                                        if is_best {
                                            span { class: "run-badge best", title: "Fastest clear at this difficulty", i { class: "fa-solid fa-trophy" } " Best" }
                                        } else if let Some(d) = delta {
                                            span {
                                                class: if d < 0 { "run-delta faster" } else if d > 0 { "run-delta slower" } else { "run-delta" },
                                                title: "Against the median clear",
                                                if d < 0 { "−" } else { "+" }
                                                {fmt_secs(d.abs())}
                                            }
                                        }
                                    }
                                    td {
                                        for t in r.tags.iter() {
                                            span { class: "run-tag small", "{t}" }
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
