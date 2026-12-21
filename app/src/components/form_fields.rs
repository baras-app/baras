use dioxus::prelude::*;

use super::multi_select::{MultiSelect, plain_entries};

#[component]
pub fn Help(text: &'static str) -> Element {
    rsx! { span { class: "help-icon", title: "{text}", "?" } }
}

/// `top` pins the label to the first line of a tall control; `mark` goes after the label (a timer's preference marker)
#[component]
pub fn Field(
    label: &'static str,
    #[props(default)] help: &'static str,
    #[props(default)] top: bool,
    #[props(default)] muted: bool,
    #[props(default)] mark: Option<Element>,
    children: Element,
) -> Element {
    rsx! {
        div { class: if top { "field top" } else { "field" },
            span { class: if muted { "field-label muted" } else { "field-label" },
                "{label}"
                if !help.is_empty() { Help { text: help } }
                {mark}
            }
            div { class: "field-control", {children} }
        }
    }
}

#[component]
pub fn CheckField(
    label: &'static str,
    #[props(default)] help: &'static str,
    checked: bool,
    #[props(default)] nested: bool,
    on_change: EventHandler<bool>,
) -> Element {
    rsx! {
        div { class: if nested { "field check nested" } else { "field check" },
            label { class: "field-check",
                input { r#type: "checkbox", checked, onchange: move |e| on_change.call(e.checked()) }
                "{label}"
                if !help.is_empty() { Help { text: help } }
            }
        }
    }
}

#[component]
pub fn TextField(
    label: &'static str,
    #[props(default)] help: &'static str,
    value: String,
    #[props(default)] placeholder: &'static str,
    #[props(default)] mark: Option<Element>,
    on_input: EventHandler<String>,
) -> Element {
    rsx! {
        Field { label, help, mark,
            input { r#type: "text", value, placeholder, oninput: move |e| on_input.call(e.value()) }
        }
    }
}

/// Kept with the entry and shown in the editor only
#[component]
pub fn NoteField(
    value: Option<String>,
    #[props(default)] mark: Option<Element>,
    on_input: EventHandler<Option<String>>,
) -> Element {
    let text = value.unwrap_or_default();
    rsx! {
        Field { label: "Note", help: "A note for whoever edits this next. Shown in the editor only, never in game.", top: true, mark,
            textarea {
                class: "field-note",
                rows: "2",
                placeholder: "(optional)",
                value: "{text}",
                oninput: move |e| {
                    let v = e.value();
                    on_input.call((!v.trim().is_empty()).then_some(v));
                },
            }
        }
    }
}

/// The raw text is passed on so callers decide how to parse (and whether blank means "none")
#[component]
pub fn NumberField(
    label: &'static str,
    #[props(default)] help: &'static str,
    value: String,
    #[props(default)] unit: &'static str,
    #[props(default)] min: &'static str,
    #[props(default)] max: String,
    #[props(default = "any")] step: &'static str,
    #[props(default)] placeholder: &'static str,
    #[props(default)] mark: Option<Element>,
    on_input: EventHandler<String>,
) -> Element {
    rsx! {
        Field { label, help, mark,
            input {
                class: "field-number",
                r#type: "number",
                value,
                min,
                max,
                step,
                placeholder,
                oninput: move |e| on_input.call(e.value()),
            }
            if !unit.is_empty() { span { class: "field-unit", "{unit}" } }
        }
    }
}

#[component]
pub fn PickField(
    label: &'static str,
    #[props(default)] help: &'static str,
    /// Shown when nothing is picked, e.g. "No overlay"
    none_label: &'static str,
    /// Plural noun for several picks, e.g. "overlays"
    noun: &'static str,
    options: Vec<String>,
    picked: Vec<String>,
    #[props(default)] mark: Option<Element>,
    on_change: EventHandler<Vec<String>>,
) -> Element {
    rsx! {
        Field { label, help, mark,
            MultiSelect { any_label: none_label, noun, entries: plain_entries(&options), picked, on_change }
        }
    }
}

#[component]
pub fn TogglePill(label: String, active: bool, on_click: EventHandler<()>) -> Element {
    rsx! {
        button {
            class: if active { "toggle-btn active" } else { "toggle-btn" },
            onclick: move |_| on_click.call(()),
            "{label}"
        }
    }
}

#[component]
pub fn SubSection(title: &'static str, #[props(default)] help: &'static str, children: Element) -> Element {
    rsx! {
        div { class: "form-subsection",
            div { class: "form-subsection-title",
                "{title}"
                if !help.is_empty() { Help { text: help } }
            }
            {children}
        }
    }
}

#[component]
pub fn Deprecated(note: &'static str) -> Element {
    rsx! {
        div { class: "field-deprecated",
            i { class: "fa-solid fa-triangle-exclamation" }
            " {note}"
        }
    }
}
