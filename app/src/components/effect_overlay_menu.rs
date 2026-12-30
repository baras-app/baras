use dioxus::html::geometry::ClientPoint;
use dioxus::prelude::*;

use super::effect_form_sections::effect_targets;
use super::multi_select::{CheckList, plain_entries};
use crate::types::DisplayTarget;

/// Sits outside the list: a row clips whatever opens inside it
#[component]
pub(crate) fn EffectOverlayMenu(
    name: String,
    targets: Vec<DisplayTarget>,
    at: ClientPoint,
    on_change: EventHandler<Vec<DisplayTarget>>,
    on_close: EventHandler<()>,
) -> Element {
    let labels: Vec<String> = effect_targets().map(|t| t.label().to_string()).collect();
    rsx! {
        div { class: "nav-menu-backdrop", onclick: move |_| on_close.call(()) }
        div {
            class: "nav-menu-list kit-overlay-menu",
            style: "left: min({at.x}px, calc(100vw - 16em)); top: min({at.y}px, calc(100vh - 27em));",
            div { class: "multi-select-group truncate", "{name}" }
            CheckList {
                any_label: "No Overlay",
                entries: plain_entries(&labels),
                picked: targets.iter().map(|t| t.label().to_string()).collect::<Vec<_>>(),
                on_change: move |picked: Vec<String>| {
                    on_change.call(effect_targets().filter(|t| picked.iter().any(|p| p == t.label())).collect());
                },
            }
        }
    }
}
