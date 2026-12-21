use dioxus::prelude::*;

/// Dialog shell: backdrop, panel, header, body, optional footer.
/// `on_close` closes on a backdrop click or Escape; leave it out for a dialog that must be answered.
/// `sheet` is the wide look of the changelog: header strip, gold title, scrolling body.
#[component]
pub fn Modal(
    #[props(into)] title: String,
    #[props(default)] icon: &'static str,
    on_close: Option<EventHandler<()>>,
    #[props(default)] close_button: bool,
    #[props(default)] sheet: bool,
    #[props(default)] class: &'static str,
    header: Option<Element>,
    footer: Option<Element>,
    children: Element,
) -> Element {
    let (panel, head, close_class) = if sheet {
        ("changelog-modal", "changelog-header", "btn btn-close")
    } else {
        ("modal-content", "modal-header", "btn btn-xs btn-ghost")
    };
    let close = move |_| {
        if let Some(h) = on_close {
            h.call(());
        }
    };

    rsx! {
        div { class: "modal-overlay", onclick: close,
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
                        button { class: close_class, title: "Close", onclick: close, i { class: "fa-solid fa-xmark" } }
                    }
                }
                if sheet {
                    div { class: "changelog-content", {children} }
                } else {
                    {children}
                }
                if let Some(footer) = footer {
                    div { class: "modal-footer", {footer} }
                }
            }
        }
    }
}
