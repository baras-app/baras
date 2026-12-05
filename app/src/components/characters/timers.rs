//! Timers matrix: characters down, operations with a timed run across, the
//! number of timers (logged plus added by hand) in each cell.

use dioxus::prelude::*;

use baras_types::characters::{CharacterRow, OperationRef};

use crate::components::class_icons::get_role_icon;

use super::table::FactionIcon;

#[component]
pub fn TimerMatrix(
    rows: Vec<CharacterRow>,
    operations: Vec<OperationRef>,
    on_edit: EventHandler<CharacterRow>,
) -> Element {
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
                        th { class: "matrix-char", "Character" }
                        for (o, n) in operations.iter().zip(earned.iter()) {
                            th { class: "matrix-op", title: "{o.name} · {n} characters with a timer",
                                span { class: "matrix-op-name", "{o.name}" }
                                if *n > 0 { span { class: "matrix-op-count", "{n}" } }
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
                                                if !row.roles.is_empty() {
                                                    span { class: "matrix-char-roles",
                                                        for r in row.roles.iter() {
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
