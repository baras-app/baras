//! The tip of the day card (bottom-left; toasts own bottom-right). See `crate::tips`.

use dioxus::prelude::*;
use wasm_bindgen::JsCast;

use crate::api;
use crate::components::{SettingsSection, ToastSeverity, use_toast};
use crate::tips::{TIPS, Tip, TipCtl, neighbour};
use crate::types::UiSessionState;

#[component]
pub fn TipCard(
    ui_state: Signal<UiSessionState>,
    settings_section: Signal<SettingsSection>,
    selected_overlay_tab: Signal<String>,
) -> Element {
    let mut toast = use_toast();
    let TipCtl { mut tip, review } = use_context::<TipCtl>();
    let Some(t) = tip() else {
        return rsx! {};
    };

    rsx! {
        div { class: "panel tip-card text-left text-sm", role: "status",
            div { class: "flex items-center gap-sm",
                i { class: "fa-solid fa-lightbulb text-warning" }
                span { class: "font-medium flex-1", "Tip" }
                if review() {
                    span { class: "text-muted", "{t.id} · {position(t)}/{TIPS.len()}" }
                    button {
                        class: "btn btn-xs btn-ghost",
                        title: "Previous tip",
                        onclick: move |_| tip.set(Some(neighbour(t.id, false))),
                        i { class: "fa-solid fa-chevron-left" }
                    }
                    button {
                        class: "btn btn-xs btn-ghost",
                        title: "Next tip",
                        onclick: move |_| tip.set(Some(neighbour(t.id, true))),
                        i { class: "fa-solid fa-chevron-right" }
                    }
                }
                button {
                    class: "btn btn-xs btn-ghost",
                    title: "Close (the tip may come back another day)",
                    onclick: move |_| tip.set(None),
                    i { class: "fa-solid fa-xmark" }
                }
            }
            // `**…**` in a tip's text marks a shortcut or a control's name
            p { class: "text-secondary mt-sm mb-sm",
                for (i, part) in t.text.split("**").enumerate() {
                    if i % 2 == 1 {
                        strong { "{part}" }
                    } else {
                        "{part}"
                    }
                }
            }
            div { class: "flex justify-end gap-sm",
                button {
                    class: "btn btn-xs btn-ghost",
                    onclick: move |_| {
                        if review() {
                            tip.set(Some(neighbour(t.id, true)));
                            return;
                        }
                        tip.set(None);
                        let id = t.id;
                        spawn(async move {
                            let change = move |cfg: &mut crate::types::AppConfig| cfg.tips.dismissed.push(id.to_string());
                            if let Err(err) = api::patch_config(change).await {
                                toast.show(format!("Failed to save tip: {err}"), ToastSeverity::Normal);
                            }
                        });
                    },
                    "Don't Show This Tip Again"
                }
                // An Analysis view shows nothing until an encounter is picked
                if let Some(target) = &t.target
                    && (target.view.is_none() || ui_state.read().data_explorer.selected_encounter.is_some())
                {
                    button {
                        class: "btn btn-xs btn-primary",
                        onclick: move |_| {
                            if !review() {
                                tip.set(None);
                            }
                            ui_state.write().active_tab = target.tab;
                            if let Some(section) = target.section {
                                settings_section.set(section);
                            }
                            if let Some(key) = target.overlay {
                                selected_overlay_tab.set(key.to_string());
                            }
                            spawn(show(target.view, target.anchor));
                        },
                        "Show Me"
                    }
                }
            }
        }
    }
}

/// 1-based place in the list, for review mode's counter
fn position(t: &Tip) -> usize {
    TIPS.iter().position(|x| x.id == t.id).map_or(0, |i| i + 1)
}

/// Once the tab has rendered: click the Analysis view tab, then reveal the anchor
async fn show(view: Option<&'static str>, anchor: Option<&'static str>) {
    gloo_timers::future::TimeoutFuture::new(100).await;
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    if let Some(view) = view
        && let Ok(Some(tab)) = doc.query_selector(&format!("[data-view=\"{view}\"]"))
        && let Ok(tab) = tab.dyn_into::<web_sys::HtmlElement>()
    {
        tab.click();
        gloo_timers::future::TimeoutFuture::new(100).await;
    }
    if let Some(anchor) = anchor {
        crate::utils::reveal(anchor).await;
    }
}
