use dioxus::prelude::*;

use crate::api;

#[component]
pub(super) fn OneDriveNote(dir: String) -> Element {
    let mut dismissed = use_signal(|| true);
    let on_onedrive = use_resource(use_reactive!(|dir| async move { api::is_onedrive_path(&dir).await }));
    use_future(move || async move {
        dismissed.set(api::get_config().await.is_none_or(|c| c.onedrive_note_dismissed));
    });

    if dismissed() || !on_onedrive.read().unwrap_or(false) {
        return rsx! {};
    }
    rsx! {
        div { class: "hint hint-warning",
            i { class: "fa-solid fa-cloud" }
            span {
                "Your logs are in a OneDrive folder. To avoid delays and offline errors, right-click CombatLogs in File Explorer and choose 'Always keep on this device'."
            }
            button {
                class: "btn btn-xs btn-ghost",
                title: "Dismiss",
                onclick: move |_| {
                    dismissed.set(true);
                    crate::state::Config::save("settings", |cfg| cfg.onedrive_note_dismissed = true);
                },
                i { class: "fa-solid fa-xmark" }
            }
        }
    }
}
