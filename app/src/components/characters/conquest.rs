use dioxus::prelude::*;

use baras_types::characters::CharacterRow;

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
    on_toggle: EventHandler<String>,
) -> Element {
    rsx! {
        div { class: "pull-history-table-wrap lockout-matrix-wrap",
            table { class: "pull-history-table lockout-matrix timer-matrix",
                thead {
                    tr {
                        th { class: "matrix-char", "Character" }
                        th { class: "matrix-op", title: "Clears at the weekly reset", "This Week" }
                        th { class: "matrix-op", "Last Done" }
                    }
                }
                tbody {
                    if rows.is_empty() {
                        tr { td { colspan: "3", class: "library-empty", "No characters match." } }
                    }
                    for row in rows.iter() {
                        {
                            let (r, key) = (row.clone(), row.key.clone());
                            rsx! {
                                tr { key: "{row.key}",
                                    td { class: "matrix-char",
                                        button { class: "matrix-char-btn", title: "Edit {row.name}", onclick: move |_| on_edit.call(r.clone()),
                                            FactionIcon { faction: row.faction }
                                            span { class: "matrix-char-text",
                                                span { class: "matrix-char-name", "{row.name}" }
                                            }
                                        }
                                    }
                                    td { class: if row.conquest_done { "matrix-cell timer-cell earned" } else { "matrix-cell timer-cell" },
                                        input {
                                            r#type: "checkbox",
                                            checked: row.conquest_done,
                                            title: "Conquest done this week",
                                            onchange: move |_| on_toggle.call(key.clone()),
                                        }
                                    }
                                    td { class: "matrix-cell timer-cell",
                                        if let Some(ms) = row.conquest_ms {
                                            {crate::display::date_short(&local_date(ms))}
                                        } else {
                                            span { class: "text-muted", "—" }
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
