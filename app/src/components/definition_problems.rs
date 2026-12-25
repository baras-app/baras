use dioxus::prelude::*;

use crate::components::modal::Modal;
use crate::types::DefinitionProblem;

/// Renders nothing without problems
#[component]
pub fn DefinitionProblems(problems: Vec<DefinitionProblem>) -> Element {
    let mut open = use_signal(|| false);
    if problems.is_empty() {
        return rsx! {};
    }
    let title = match problems.iter().all(|p| p.is_reference) {
        true => "Broken References",
        false => "Definition Problems",
    };

    rsx! {
        div { class: "hint hint-warning mb-sm",
            i { class: "fa-solid fa-triangle-exclamation" }
            span { "{title} ({problems.len()})" }
            button { class: "btn btn-sm", onclick: move |_| open.set(true), "Show" }
        }
        if open() {
            Modal {
                title,
                icon: "fa-triangle-exclamation",
                sheet: true,
                close_button: true,
                on_close: move |_| open.set(false),
                div { class: "import-body",
                    for p in problems {
                        section { class: "import-boss",
                            div { class: "import-boss-head",
                                span { class: "import-boss-name",
                                    {p.item.clone().unwrap_or_else(|| file_name(&p.file).to_string())}
                                }
                                if let Some(boss) = &p.boss {
                                    span { class: "tag tag-muted", "{boss}" }
                                }
                            }
                            div { class: "text-sm", "{p.message}" }
                            div { class: "text-xs text-muted", title: "{p.file}",
                                {file_name(&p.file).to_string()}
                                if let Some(line) = p.line {
                                    ", line {line}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn file_name(path: &str) -> &str {
    match path.rsplit(['/', '\\']).next() {
        Some(name) if !name.is_empty() => name,
        _ => "Definitions",
    }
}
