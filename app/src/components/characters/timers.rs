//! Timers matrix: characters down, operations with a timed run across, the
//! number of timers (logged plus added by hand) in each cell.

use dioxus::prelude::*;

use baras_types::characters::{CharacterRow, OperationRef};

use crate::components::class_icons::get_role_icon;

use super::table::FactionIcon;

#[derive(Clone, Copy, PartialEq)]
enum Column {
    /// Number of titles the character holds
    Titles,
    Operation(i64),
}

fn count(row: &CharacterRow, area_id: i64) -> u32 {
    row.timers
        .iter()
        .find(|t| t.area_id == area_id)
        .map_or(0, |t| t.total())
}

#[component]
pub fn TimerMatrix(
    rows: Vec<CharacterRow>,
    operations: Vec<OperationRef>,
    on_edit: EventHandler<CharacterRow>,
) -> Element {
    // None keeps the roster's order; the flag is descending
    let mut sort: Signal<Option<(Column, bool)>> = use_signal(|| None);
    let mut rows = rows;
    if let Some((column, desc)) = sort() {
        let value = |r: &CharacterRow| match column {
            Column::Titles => operations.iter().filter(|o| count(r, o.area_id) > 0).count() as u32,
            Column::Operation(id) => count(r, id),
        };
        rows.sort_by(|a, b| {
            let ord = value(a).cmp(&value(b));
            if desc { ord.reverse() } else { ord }
        });
    }
    let sort_class = move |c: Column| match sort() {
        Some((s, true)) if s == c => "sortable-header sorted desc",
        Some((s, false)) if s == c => "sortable-header sorted asc",
        _ => "sortable-header",
    };
    // Most first, then fewest first
    let mut on_sort = move |c: Column| {
        let desc = !matches!(sort(), Some((s, true)) if s == c);
        sort.set(Some((c, desc)));
    };

    // Characters with each column's timer, for the header
    let earned: Vec<usize> = operations
        .iter()
        .map(|o| {
            rows.iter()
                .filter(|r| r.timers.iter().any(|t| t.area_id == o.area_id && t.total() > 0))
                .count()
        })
        .collect();

    rsx! {
        div { class: "pull-history-table-wrap lockout-matrix-wrap",
            table { class: "pull-history-table lockout-matrix timer-matrix",
                thead {
                    tr {
                        th { class: "matrix-char {sort_class(Column::Titles)}", title: "Sort by titles held", onclick: move |_| on_sort(Column::Titles), "Character" }
                        for (o, n) in operations.iter().zip(earned.iter()) {
                            th { class: "matrix-op {sort_class(Column::Operation(o.area_id))}", title: "{o.name} · {n} characters with a timer · click to sort",
                                onclick: { let id = o.area_id; move |_| on_sort(Column::Operation(id)) },
                                span { class: "matrix-op-name", "{o.name}" }
                                if *n > 0 { span { class: "matrix-op-count", "{n}" } }
                                if let Some(title) = &o.timer_title { span { class: "matrix-op-title", "{title}" } }
                            }
                        }
                    }
                }
                tbody {
                    if rows.is_empty() {
                        tr { td { colspan: "{operations.len() + 1}", class: "library-empty", "No characters match." } }
                    }
                    for row in rows.iter() {
                        {
                            let r = row.clone();
                            rsx! {
                                tr { key: "{row.key}",
                                    td { class: "matrix-char",
                                        button { class: "matrix-char-btn", title: "Edit {row.name}", onclick: move |_| on_edit.call(r.clone()),
                                            FactionIcon { faction: row.faction }
                                            span { class: "matrix-char-text",
                                                span { class: "matrix-char-name", "{row.name}" }
                                                if !row.geared_roles.is_empty() {
                                                    span { class: "matrix-char-roles",
                                                        for r in row.roles.iter().filter(|r| row.geared_roles.contains(&r.name)) {
                                                            if let Some(icon) = get_role_icon(&r.icon) { img { src: *icon, alt: "{r.name}", title: "{r.name}" } }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    for o in operations.iter() {
                                        {
                                            // A fully discounted operation stays blank
                                            let count = row.timers.iter().find(|t| t.area_id == o.area_id && t.total() > 0);
                                            rsx! {
                                                td { class: if count.is_some() { "matrix-cell timer-cell earned" } else { "matrix-cell timer-cell" },
                                                    // No timer: blank, like the run tables' zero cells
                                                    if let Some(c) = count {
                                                        span { class: "timer-count", title: "{o.name}: {c.logged} logged, {c.manual:+} adjusted", "{c.total()}" }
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
}
