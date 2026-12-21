use dioxus::prelude::*;

use baras_types::history::ArchiveMoveReport;

use super::rows::SettingRow;
use crate::api;
use crate::components::{ToastSeverity, use_toast};
use crate::state::use_config;

fn summary(r: &ArchiveMoveReport) -> String {
    let mut text = format!("Moved {} archives", r.moved);
    if !r.skipped.is_empty() {
        text.push_str(&format!(", {} skipped (already in the new folder)", r.skipped.len()));
    }
    if !r.failed.is_empty() {
        text.push_str(&format!(", {} failed", r.failed.len()));
    }
    text
}

#[component]
pub(super) fn ArchiveFolder() -> Element {
    let mut toast = use_toast();
    let mut folder = use_signal(String::new);
    let mut moving = use_signal(|| false);
    // A non-Live game environment always archives into its own folder
    let mut env_name = use_signal(|| None::<String>);
    let config = use_config().value;
    let is_custom = use_memo(move || env_name.read().is_none() && config.read().archive_directory.is_some());
    // The folder a move left archives behind in, for "Retry move"
    let leftover = use_memo(move || config.read().archive_move_from.clone());

    let loaded = use_resource(|| async move {
        (
            api::get_archive_directory().await,
            api::get_game_environments().await.active,
        )
    });
    use_effect(move || {
        if let Some((dir, env)) = loaded.read().as_ref() {
            folder.set(dir.clone().unwrap_or_default());
            env_name.set(env.clone());
        }
    });

    // target None = default; retry_from re-runs a partial move
    let mut start = move |target: Option<String>, retry_from: Option<String>| {
        moving.set(true);
        spawn(async move {
            let result = match &retry_from {
                Some(from) => api::retry_archive_move(from).await,
                None => api::set_archive_directory(target.as_deref()).await,
            };
            moving.set(false);
            if let Some(report) = toast.ok(result, "Couldn't move the archive") {
                let severity = if report.failed.is_empty() {
                    ToastSeverity::Success
                } else {
                    ToastSeverity::Normal
                };
                toast.show(summary(&report), severity);
                folder.set(api::get_archive_directory().await.unwrap_or_default());
            }
        });
    };

    let busy = moving();
    let shown = match env_name() {
        Some(env) => format!("{env} Environment Folder"),
        None if is_custom() => folder(),
        None => "Default (BARAS Config Folder)".to_string(),
    };
    rsx! {
        SettingRow { label: "Archive Folder", hint: shown,
            if env_name().is_none() {
                if is_custom() {
                    button {
                        class: "btn btn-sm",
                        disabled: busy,
                        onclick: move |_| start(None, None),
                        "Default"
                    }
                }
                button {
                    class: "btn btn-sm",
                    disabled: busy,
                    onclick: move |_| {
                        spawn(async move {
                            if let Some(path) = api::pick_archive_directory().await {
                                start(Some(path), None);
                            }
                        });
                    },
                    i { class: "fa-solid fa-folder-open" }
                    if busy { " Moving Archives…" } else { " Change" }
                }
            }
        }
        if let Some(from) = leftover() {
            div { class: "app-settings-row",
                div { class: "hint hint-warning",
                    i { class: "fa-solid fa-triangle-exclamation" }
                    span { "Some archives are still in {from}." }
                }
                button {
                    class: "btn btn-sm",
                    disabled: busy,
                    onclick: move |_| start(None, Some(from.clone())),
                    "Retry Move"
                }
            }
        }
    }
}
