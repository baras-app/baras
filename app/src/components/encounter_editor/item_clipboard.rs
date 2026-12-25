use dioxus::core::spawn_forever;
use dioxus::prelude::*;

use crate::api;
use crate::components::toast::{ToastSeverity, use_toast};
use crate::types::{BossWithPath, EncounterItem};

#[component]
pub(super) fn CopyItemEntry(item: EncounterItem) -> Element {
    let mut toast = use_toast();
    rsx! {
        button {
            class: "nav-menu-item",
            title: "Copy as TOML to paste onto another boss or share",
            onclick: move |_| {
                let item = item.clone();
                // The click closes the menu, which drops this button and any task it owns
                spawn_forever(async move {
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

#[component]
pub(super) fn PasteItemButton(
    kind: &'static str,
    boss: BossWithPath,
    on_pasted: EventHandler<EncounterItem>,
) -> Element {
    let mut toast = use_toast();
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
                    if let Some(item) = toast.ok(pasted, "") {
                        on_pasted.call(item);
                        toast.show("Pasted", ToastSeverity::Success);
                    }
                });
            },
            i { class: "fa-solid fa-paste" }
            " Paste"
        }
    }
}
