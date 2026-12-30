use dioxus::prelude::*;
use wasm_bindgen::JsCast;

/// WebKitGTK's page process aborts, freezing the window, when a dialog is removed with a text
/// selection in it. A click on the backdrop starts one, so it is cleared here, not on mouse down
fn drop_dialog_selection() {
    let Some(selection) = web_sys::window().and_then(|w| w.get_selection().ok().flatten()) else {
        return;
    };
    let Some(anchor) = selection.anchor_node() else { return };
    let element = anchor
        .dyn_ref::<web_sys::Element>()
        .cloned()
        .or_else(|| anchor.parent_element());
    if element.is_some_and(|e| matches!(e.closest(".modal-overlay"), Ok(Some(_)))) {
        let _ = selection.remove_all_ranges();
    }
}

/// Dialog shell: backdrop, panel, header, body, optional footer.
/// `on_close` closes on a backdrop click or Escape; leave it out for a dialog that must be answered.
/// `sticky` ignores backdrop clicks: only the close button or Escape (through that button) closes it.
/// `sheet` is the wide look of the changelog: header strip, gold title, scrolling body.
#[component]
pub fn Modal(
    #[props(into)] title: String,
    #[props(default)] icon: &'static str,
    on_close: Option<EventHandler<()>>,
    #[props(default)] close_button: bool,
    #[props(default)] sticky: bool,
    #[props(default)] sheet: bool,
    #[props(default)] class: &'static str,
    header: Option<Element>,
    footer: Option<Element>,
    children: Element,
) -> Element {
    use_drop(drop_dialog_selection);
    let (panel, head, foot, close_class) = if sheet {
        (
            "changelog-modal",
            "changelog-header",
            "changelog-footer",
            "btn btn-close",
        )
    } else {
        ("modal-content", "modal-header", "modal-footer", "btn btn-xs btn-ghost")
    };
    let close = move |_| {
        if let Some(h) = on_close {
            h.call(());
        }
    };

    rsx! {
        div {
            class: "modal-overlay",
            onclick: move |e| {
                if !sticky {
                    close(e);
                }
            },
            div { class: "{panel} {class}", onclick: move |e| e.stop_propagation(),
                div { class: head,
                    h3 {
                        if !icon.is_empty() {
                            i { class: "fa-solid {icon}" }
                            " "
                        }
                        "{title}"
                    }
                    {header}
                    if close_button {
                        button { class: close_class, title: "Close", "data-esc-close": true, onclick: close, i { class: "fa-solid fa-xmark" } }
                    }
                }
                if sheet {
                    div { class: "changelog-content", {children} }
                } else {
                    {children}
                }
                if let Some(footer) = footer {
                    div { class: foot, {footer} }
                }
            }
        }
    }
}

/// Question with Cancel and one action button. `on_cancel` also runs on a backdrop click or
/// Escape unless `sticky`. `children` adds to the body, `actions` adds buttons after the action.
#[component]
pub fn ConfirmDialog(
    #[props(into)] question: String,
    #[props(into)] consequence: String,
    #[props(into)] confirm_label: String,
    #[props(default = "btn-danger")] tone: &'static str,
    #[props(default = "Cancel")] cancel_label: &'static str,
    #[props(default)] sticky: bool,
    on_confirm: EventHandler<()>,
    on_cancel: EventHandler<()>,
    actions: Option<Element>,
    children: Element,
) -> Element {
    rsx! {
        Modal {
            title: question,
            class: "discard-prompt",
            sticky,
            on_close: on_cancel,
            footer: rsx! {
                button { class: "btn btn-sm", onclick: move |_| on_cancel.call(()), "{cancel_label}" }
                button { class: "btn {tone} btn-sm", onclick: move |_| on_confirm.call(()), "{confirm_label}" }
                {actions}
            },
            p { "{consequence}" }
            {children}
        }
    }
}
