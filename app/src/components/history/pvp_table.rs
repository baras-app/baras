//! The PvP match table: sortable, paged, every row opens its match, and a
//! match can be hidden from the numbers (listed dimmed while "Show hidden"
//! is on). Sorted by date, matches sit under a divider per day (as Raid
//! Summaries' recent runs) and show only their time.

use dioxus::prelude::*;

use baras_types::formatting;
use baras_types::history::PvpMatchRow;

use super::heatmap::day_of;
use super::overview::short_ts;
use super::pvp_boards::names;
use super::pvp_trends::shown;
use super::run_table::day_label;
use super::scroll::Paged;
use crate::api;
use crate::components::class_icons::{get_class_icon, get_role_icon};
use crate::components::use_file_opener;

const TABLE_ID: &str = "hist-pvp-table";

#[derive(Clone, Copy, PartialEq)]
enum PvpSort {
    Date,
    Map,
    Duration,
    Character,
    Damage,
    Healing,
}

/// A table line: a day divider, or a match
enum Row<'a> {
    Day(i64),
    Match(&'a PvpMatchRow),
}

/// Result cell: arenas carry the round score; warzones have no outcome
fn result(r: &PvpMatchRow) -> (String, &'static str) {
    if !r.arena {
        return ("—".into(), "pvp-no-result");
    }
    let (w, l) = r.score();
    match r.won {
        Some(true) => (format!("Win {w}–{l}"), "pull-result kill"),
        Some(false) => (format!("Loss {w}–{l}"), "pull-result wipe"),
        None => (format!("Undecided {w}–{l}"), "pull-result reset"),
    }
}

/// `filtered` holds every match the page's filters keep, hidden ones too.
/// `on_hidden` fires after a match is hidden or shown again.
#[component]
pub(super) fn PvpTable(
    filtered: ReadSignal<Vec<PvpMatchRow>>,
    arena: bool,
    show_hidden: bool,
    european: bool,
    paged: Paged,
    on_hidden: EventHandler<()>,
) -> Element {
    let opener = use_file_opener();
    let mut sort_key = use_signal(|| PvpSort::Date);
    let mut sort_desc = use_signal(|| true);

    let read = filtered.read();
    let mut listed: Vec<&PvpMatchRow> = read.iter().filter(|r| show_hidden || !r.hidden).collect();
    let listed_total = listed.len();
    let (key, desc) = (sort_key(), sort_desc());
    listed.sort_by(|a, b| {
        let ord = match key {
            PvpSort::Date => a.timestamp.cmp(&b.timestamp),
            PvpSort::Map => a.map.cmp(&b.map),
            PvpSort::Duration => a.duration_seconds.cmp(&b.duration_seconds),
            PvpSort::Character => a.character.cmp(&b.character),
            PvpSort::Damage => a.stats.map(|s| s.damage).cmp(&b.stats.map(|s| s.damage)),
            PvpSort::Healing => a.stats.map(|s| s.healing).cmp(&b.stats.map(|s| s.healing)),
        };
        if desc { ord.reverse() } else { ord }
    });
    let mut on_sort = move |k: PvpSort| {
        if sort_key() == k {
            sort_desc.toggle();
        } else {
            sort_key.set(k);
            // Names read A–Z first, dates and numbers largest first
            sort_desc.set(!matches!(k, PvpSort::Map | PvpSort::Character));
        }
    };
    let sort_class = move |k: PvpSort| {
        if key != k {
            "sortable-header"
        } else if desc {
            "sortable-header sorted desc"
        } else {
            "sortable-header sorted asc"
        }
    };
    let limit = paged.limit("pvp");
    let by_day = key == PvpSort::Date;
    let cols = if arena { 12 } else { 10 };
    // A day divider before each date's first match when sorted by date
    let mut items: Vec<Row> = Vec::with_capacity(limit.min(listed_total) + 16);
    let mut last_day = None;
    for r in listed.iter().take(limit) {
        let day = day_of(&r.timestamp);
        if by_day
            && day != last_day
            && let Some(d) = day
        {
            items.push(Row::Day(d));
        }
        last_day = day;
        items.push(Row::Match(r));
    }

    rsx! {
        div { id: TABLE_ID, class: "pull-history-table-wrap", onscroll: move |_| paged.on_scroll(TABLE_ID, "pvp", listed_total),
            table { class: "pull-history-table",
                thead {
                    tr {
                        th { class: sort_class(PvpSort::Date), onclick: move |_| on_sort(PvpSort::Date), "Date" }
                        th { class: sort_class(PvpSort::Map), onclick: move |_| on_sort(PvpSort::Map), "Map" }
                        if arena { th { "Result" } }
                        th { class: sort_class(PvpSort::Duration), onclick: move |_| on_sort(PvpSort::Duration), "Duration" }
                        th { class: sort_class(PvpSort::Character), onclick: move |_| on_sort(PvpSort::Character), "Character" }
                        th { "Discipline" }
                        th { class: sort_class(PvpSort::Damage), title: "Your scoreboard damage", onclick: move |_| on_sort(PvpSort::Damage), "Damage" }
                        th { class: sort_class(PvpSort::Healing), title: "Your scoreboard healing", onclick: move |_| on_sort(PvpSort::Healing), "Healing" }
                        if arena {
                            th { title: "Whole match: either side won two rounds", "Full" }
                        }
                        th { "With" }
                        th { "Against" }
                        th {}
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
                            Row::Match(r) => {
                            let (label, class) = result(r);
                            let path = r.path.clone();
                            let encounter_id = r.encounter_id;
                            let with = names(r, true).join(", ");
                            let against = names(r, false).join(", ");
                            let (filename, start_ms, is_hidden) = (r.filename.clone(), r.start_ms, r.hidden);
                            rsx! {
                                tr { key: "{r.filename}:{r.encounter_id}",
                                    class: match (path.is_some(), is_hidden) {
                                        (true, true) => "run-row pull-hidden",
                                        (true, false) => "run-row",
                                        (false, true) => "pull-hidden",
                                        (false, false) => "",
                                    },
                                    // The whole row opens the match; the action cell keeps its own clicks
                                    onclick: {
                                        let path = path.clone();
                                        move |_| {
                                            if let Some(path) = path.clone() && !opener.busy() {
                                                opener.open(path, Some(encounter_id));
                                            }
                                        }
                                    },
                                    td {
                                        if by_day {
                                            {crate::display::clock_iso(crate::display::clock_12h(), &r.timestamp, false)}
                                        } else {
                                            {short_ts(&r.timestamp)}
                                        }
                                    }
                                    td { "{r.map}" }
                                    if arena { td { span { class: "{class}", "{label}" } } }
                                    td { class: "num", {formatting::format_duration(r.duration_seconds)} }
                                    td { "{r.character}" }
                                    td {
                                        span { class: "pull-discipline",
                                            if let Some(icon) = r.role_icon.as_deref().and_then(get_role_icon) {
                                                img { class: "role-icon", src: *icon, alt: "" }
                                            }
                                            if let Some(icon) = r.discipline_icon.as_deref().and_then(get_class_icon) {
                                                img { class: "discipline-icon", src: *icon, alt: "" }
                                            }
                                            {r.discipline.clone().unwrap_or_else(|| "-".into())}
                                        }
                                    }
                                    td { class: "num", {r.stats.map_or_else(|| "—".into(), |s| shown(s.damage, true, european))} }
                                    td { class: "num", {r.stats.map_or_else(|| "—".into(), |s| shown(s.healing, true, european))} }
                                    if arena {
                                        td {
                                            if r.won.is_some() {
                                                span { class: "pull-result kill", title: "Whole match", i { class: "fa-solid fa-check" } }
                                            } else {
                                                span { class: "pvp-no-result", title: "Neither side won two rounds", "Partial" }
                                            }
                                        }
                                    }
                                    td { class: "people", title: "{with}", "{with}" }
                                    td { class: "people", title: "{against}", "{against}" }
                                    td { onclick: move |e| e.stop_propagation(),
                                        if let Some(path) = path.clone() {
                                            button {
                                                class: "btn btn-xs btn-ghost",
                                                title: "Open in Analysis",
                                                disabled: opener.busy(),
                                                onclick: move |_| opener.open(path.clone(), Some(encounter_id)),
                                                i { class: "fa-solid fa-magnifying-glass-chart" }
                                            }
                                        } else {
                                            span { class: "pull-log-missing", title: "Log file no longer on disk", i { class: "fa-solid fa-file-circle-xmark" } }
                                        }
                                        button {
                                            class: "btn btn-xs btn-ghost",
                                            title: if is_hidden { "Count this match again" } else { "Hide this match (bugged or misdetected) from the numbers" },
                                            onclick: move |_| {
                                                let filename = filename.clone();
                                                spawn(async move {
                                                    if api::set_pull_hidden(&filename, start_ms, !is_hidden).await.is_ok() {
                                                        on_hidden.call(());
                                                    }
                                                });
                                            },
                                            i { class: if is_hidden { "fa-solid fa-eye" } else { "fa-solid fa-eye-slash" } }
                                        }
                                    }
                                }
                            }
                            }
                        }
                    }
                }
            }
            if limit < listed_total {
                div { class: "history-more",
                    span { class: "history-more-count", "Showing {limit} of {listed_total}" }
                    button { class: "btn btn-xs", onclick: move |_| paged.show_all("pvp"), "Show All" }
                }
            }
        }
    }
}
