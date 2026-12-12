//! Copy one encounter item to the clipboard as TOML, and paste such a copy onto
//! the open boss as a new item.

use dioxus::prelude::*;

use crate::api;
use crate::components::toast::{ToastSeverity, use_toast};
use crate::types::{BossWithPath, EncounterItem};

/// "Copy" entry for an item's more menu
#[component]
pub(super) fn CopyItemEntry(item: EncounterItem) -> Element {
    let mut toast = use_toast();
    rsx! {
        button {
            class: "nav-menu-item",
            title: "Copy as TOML to paste onto another boss or share",
            onclick: move |_| {
                let item = item.clone();
                spawn(async move {
                    match api::copy_encounter_item(&item).await {
                        Ok(()) => toast.show("Copied", ToastSeverity::Success),
                        Err(e) => toast.show(e, ToastSeverity::Normal),
                    }
                });
            },
            i { class: "fa-solid fa-copy" }
            "Copy"
        }
    }
}

/// Adds the copied `kind` item ("timer", "phase", …) on the clipboard to the boss
#[component]
pub(super) fn PasteItemButton(
    kind: &'static str,
    boss: BossWithPath,
    on_pasted: EventHandler<EncounterItem>,
    on_status: EventHandler<(String, bool)>,
) -> Element {
    rsx! {
        button {
            class: "btn btn-sm",
            title: "Add a copied {kind} from the clipboard",
            onclick: move |_| {
                let (boss_id, file_path) = (boss.boss.id.clone(), boss.file_path.clone());
                spawn(async move {
                    let pasted = match api::read_clipboard_text().await {
                        Ok(text) => api::paste_encounter_item(&boss_id, &file_path, kind, &text).await,
                        Err(e) => Err(e),
                    };
                    match pasted {
                        Ok(item) => {
                            on_pasted.call(item);
                            on_status.call(("Pasted".to_string(), false));
                        }
                        Err(e) => on_status.call((e, true)),
                    }
                });
            },
            i { class: "fa-solid fa-paste" }
            " Paste"
        }
    }
}
