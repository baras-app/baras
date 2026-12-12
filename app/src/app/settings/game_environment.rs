//! Settings section for game environments (Live, PTS, …). Switching restarts the app.

use dioxus::prelude::*;

use crate::api;
use crate::components::{ToastSeverity, use_toast};

#[component]
pub(super) fn GameEnvironmentSettings() -> Element {
    let mut toast = use_toast();
    let mut envs = use_resource(api::get_game_environments);
    let mut new_name = use_signal(String::new);
    let mut switching = use_signal(|| false);

    let Some(state) = envs.read().clone() else {
        return rsx! {};
    };
    let locked = state.set_by_flag || switching();
    let names = std::iter::once(None).chain(state.available.iter().cloned().map(Some));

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
        div { class: "settings-section",
            h4 { "Game Environment" }
            p { class: "hint",
                "Keep a second game install, like the PTS, apart: its own log folder, history, library and characters. Overlays, effects, timers and settings are shared. Switching restarts BARAS."
            }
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
            if state.set_by_flag {
                p { class: "hint", "Set by the --env launch flag for this run." }
            } else {
                div { class: "flex items-center gap-sm env-add",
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
        }
    }
}
