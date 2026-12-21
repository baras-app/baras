use dioxus::prelude::*;

use baras_types::characters::CharacterRow;

use super::lockouts::ago;
use super::table::FactionIcon;

/// True-UTC epoch ms as a local `YYYY-MM-DD`
fn local_date(ms: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
    format!("{:04}-{:02}-{:02}", d.get_full_year(), d.get_month() + 1, d.get_date())
}

#[component]
pub fn ConquestTable(
    rows: Vec<CharacterRow>,
    on_edit: EventHandler<CharacterRow>,
    on_toggle: EventHandler<(String, bool)>,
) -> Element {
    rsx! {
        div { class: "pull-history-table-wrap characters-table-wrap",
            table { class: "pull-history-table characters-table conquest-table",
                thead {
                    tr {
                        th { "Character" }
                        th { "Guild" }
                        th { class: "conquest-center", title: "Clears at the weekly reset", "This Week" }
                        th { class: "conquest-center", "Last Completed" }
                        th { class: "conquest-center", "Last Seen" }
                    }
                }
                tbody {
                    if rows.is_empty() {
                        tr { td { colspan: "5", class: "library-empty", "No characters match." } }
                    }
                    for row in rows.iter() {
                        {
                            let (r, key, done) = (row.clone(), row.key.clone(), row.conquest_done);
                            rsx! {
                                tr { key: "{row.key}",
                                    td { class: "char-name",
                                        button { class: "matrix-char-btn", title: "Edit {row.name}", onclick: move |_| on_edit.call(r.clone()),
                                            FactionIcon { faction: row.faction }
                                            span { class: "matrix-char-name", "{row.name}" }
                                        }
                                    }
                                    td {
                                        if row.guild.is_empty() { span { class: "text-muted", "—" } } else { "{row.guild}" }
                                    }
                                    td { class: "conquest-center",
                                        button {
                                            class: if row.conquest_done { "btn btn-sm conquest-toggle done" } else { "btn btn-sm conquest-toggle" },
                                            title: if row.conquest_done { "Completed this week; click to undo" } else { "Mark completed this week" },
                                            onclick: move |_| on_toggle.call((key.clone(), !done)),
                                            if row.conquest_done { i { class: "fa-solid fa-check" } } else { "—" }
                                        }
                                    }
                                    td { class: "conquest-center",
                                        if let Some(ms) = row.conquest_ms {
                                            {crate::display::date_short(&local_date(ms))}
                                        } else {
                                            span { class: "text-muted", "—" }
                                        }
                                    }
                                    td { class: "conquest-center", title: "{row.last_seen}", {ago(&row.last_seen)} }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
