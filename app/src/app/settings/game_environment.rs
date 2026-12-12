//! Settings section for game environments (Live, PTS, …). Switching restarts the app.

use dioxus::prelude::*;

use super::rows::{SettingRow, SettingsGroup};
use crate::api;
use crate::components::{ToastSeverity, use_toast};

#[component]
pub(super) fn GameEnvironmentSettings() -> Element {
    let mut toast = use_toast();
    let mut envs = use_resource(api::get_game_environments);
    let mut new_name = use_signal(String::new);
    let mut switching = use_signal(|| false);
    // The environment waiting on the delete confirmation
    let mut confirm_delete = use_signal(|| None::<String>);

    let Some(state) = envs.read().clone() else {
        return rsx! {};
    };
    let locked = state.set_by_flag || switching();
    let names = std::iter::once(None).chain(state.available.iter().cloned().map(Some));
    let deletable: Vec<String> = state
        .available
        .iter()
        .filter(|n| state.active.as_ref() != Some(*n))
        .cloned()
        .collect();

    let add = move |_| {
        let name = new_name().trim().to_string();
        if name.is_empty() {
            return;
        }
        spawn(async move {
            match api::add_game_environment(&name).await {
                Ok(()) => {
                    new_name.set(String::new());
                    envs.restart();
                }
                Err(err) => toast.show(format!("Failed to add environment: {err}"), ToastSeverity::Normal),
            }
        });
    };

    rsx! {
        SettingsGroup {
            id: "set-env",
            title: "Game Environment",
            desc: "Keep a second game install, like the PTS, apart: its own log folder, history, library, characters, effects and timers. Overlays and settings are shared. Switching restarts BARAS.",
            note: if state.set_by_flag { "Set by the --env launch flag for this run." } else { "" },
            SettingRow {
                label: "Environment",
            div { class: "filter-pills flex-wrap",
                for name in names {
                    {
                        let active = name == state.active;
                        let label = name.clone().unwrap_or_else(|| "Live".into());
                        rsx! {
                            button {
                                key: "{label}",
                                class: if active { "seg active" } else { "seg" },
                                disabled: locked && !active,
                                onclick: move |_| {
                                    if active {
                                        return;
                                    }
                                    let name = name.clone();
                                    switching.set(true);
                                    spawn(async move {
                                        match api::switch_game_environment(name.as_deref()).await {
                                            Ok(true) => {}
                                            Ok(false) => toast.show("Saved. Restart BARAS to switch.".to_string(), ToastSeverity::Normal),
                                            Err(err) => {
                                                switching.set(false);
                                                toast.show(format!("Failed to switch environment: {err}"), ToastSeverity::Normal);
                                            }
                                        }
                                    });
                                },
                                "{label}"
                            }
                        }
                    }
                }
            }
            }
            if !state.set_by_flag {
                SettingRow { label: "Add Environment",
                    input {
                        class: "input input-sm",
                        r#type: "text",
                        placeholder: "PTS",
                        maxlength: 32,
                        value: "{new_name}",
                        oninput: move |e| new_name.set(e.value()),
                        onkeydown: move |e| {
                            if e.key() == Key::Enter {
                                add(());
                            }
                        },
                    }
                    button {
                        class: "btn btn-sm",
                        disabled: new_name().trim().is_empty(),
                        onclick: move |_| add(()),
                        i { class: "fa-solid fa-plus" }
                        " Add"
                    }
                }
            }
            SettingRow {
                label: "Copy Effects and Timers",
                hint: "A new environment starts with only the bundled effects and timers. To bring your edits over, copy the definitions folder and timer_preferences.toml into environments/<name>.",
                button {
                    class: "btn btn-sm",
                    onclick: move |_| {
                        spawn(async move {
                            if let Err(err) = api::open_config_folder().await {
                                toast.show(format!("Failed to open the BARAS folder: {err}"), ToastSeverity::Normal);
                            }
                        });
                    },
                    i { class: "fa-solid fa-folder-open" }
                    " Open BARAS Folder"
                }
            }
            if !state.set_by_flag && !deletable.is_empty() {
                SettingRow { label: "Delete Environment",
                    for name in deletable {
                        button {
                            key: "{name}",
                            class: "btn btn-sm",
                            onclick: {
                                let name = name.clone();
                                move |_| confirm_delete.set(Some(name.clone()))
                            },
                            i { class: "fa-solid fa-trash" }
                            " {name}"
                        }
                    }
                }
            }
            if let Some(name) = confirm_delete() {
                div { class: "modal-overlay", onclick: move |_| confirm_delete.set(None),
                    div { class: "modal-content discard-prompt", onclick: move |e| e.stop_propagation(),
                        div { class: "modal-header", h3 { "Delete {name}?" } }
                        p { "This deletes its history, library, characters and archived logs. The combat logs in its log folder are kept." }
                        div { class: "modal-footer",
                            button { class: "btn btn-sm", onclick: move |_| confirm_delete.set(None), "Cancel" }
                            button {
                                class: "btn btn-danger btn-sm",
                                onclick: move |_| {
                                    confirm_delete.set(None);
                                    let name = name.clone();
                                    spawn(async move {
                                        match api::delete_game_environment(&name).await {
                                            Ok(()) => envs.restart(),
                                            Err(err) => toast.show(format!("Failed to delete environment: {err}"), ToastSeverity::Normal),
                                        }
                                    });
                                },
                                "Delete"
                            }
                        }
                    }
                }
            }
        }
    }
}
