use dioxus::prelude::*;

use baras_types::characters::{CharacterRow, OperationRef};

use crate::components::class_icons::get_role_icon;
use crate::components::sort::{SortTh, use_sort};

use super::table::FactionIcon;

#[derive(Clone, Copy, PartialEq)]
enum Column {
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
    // None keeps the roster's order
    let sort = use_sort(None, true);
    let mut rows = rows;
    if let Some(column) = sort.key() {
        let value = |r: &CharacterRow| match column {
            Column::Titles => operations.iter().filter(|o| count(r, o.area_id) > 0).count() as u32,
            Column::Operation(id) => count(r, id),
        };
        rows.sort_by(|a, b| sort.apply(value(a).cmp(&value(b))));
    }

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
                        SortTh { sort, col: Some(Column::Titles), class: "matrix-char", title: "Sort by titles held", "Character" }
                        for (o, n) in operations.iter().zip(earned.iter()) {
                            SortTh { sort, col: Some(Column::Operation(o.area_id)), class: "matrix-op", title: "{o.name} · {n} characters with a timer · click to sort",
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
                                                // Always there, so every row is the same height
                                                span { class: "matrix-char-roles",
                                                    for r in row.roles.iter().filter(|r| row.geared_roles.contains(&r.name)) {
                                                        if let Some(icon) = get_role_icon(&r.icon) { img { src: *icon, alt: "{r.name}", title: "{r.name}" } }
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
