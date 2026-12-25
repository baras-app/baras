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
    let summary = match problems.len() {
        1 => "Something in your definition files is not used".to_string(),
        n => format!("{n} things in your definition files are not used"),
    };

    rsx! {
        div { class: "hint hint-warning mb-sm",
            i { class: "fa-solid fa-triangle-exclamation" }
            span { "{summary}" }
            button { class: "btn btn-sm", onclick: move |_| open.set(true), "Show" }
        }
        if open() {
            Modal {
                title: "Definition Problems",
                icon: "fa-triangle-exclamation",
                sheet: true,
                close_button: true,
                on_close: move |_| open.set(false),
                div { class: "import-body",
                    for p in problems {
                        section { class: "import-boss",
                            div { class: "import-boss-head",
                                span { class: "import-boss-name", title: "{p.file}", {file_name(&p.file).to_string()} }
                                if let Some(item) = &p.item {
                                    span { class: "tag tag-muted", "{item}" }
                                }
                                if let Some(line) = p.line {
                                    span { class: "tag tag-muted", "Line {line}" }
                                }
                            }
                            p { class: "hint", "{p.message}" }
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
