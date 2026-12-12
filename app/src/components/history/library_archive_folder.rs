//! Where archived logs live. Changing the folder moves every archive there;
//! the controls stay disabled until the move returns.

use dioxus::prelude::*;

use baras_types::history::ArchiveMoveReport;

use crate::api;
use crate::components::{ToastSeverity, use_toast};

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
pub fn ArchiveFolder() -> Element {
    let mut toast = use_toast();
    let mut folder = use_signal(String::new);
    let mut is_custom = use_signal(|| false);
    let mut moving = use_signal(|| false);
    // The folder a move left archives behind in, for "Retry move"
    let mut leftover = use_signal(|| None::<String>);
    // A non-Live game environment always archives into its own folder
    let mut env_name = use_signal(|| None::<String>);

    let loaded = use_resource(|| async move {
        (
            api::get_archive_directory().await,
            api::get_config().await,
            api::get_game_environments().await.active,
        )
    });
    use_effect(move || {
        if let Some((dir, cfg, env)) = loaded.read().as_ref() {
            folder.set(dir.clone().unwrap_or_default());
            env_name.set(env.clone());
            is_custom.set(env.is_none() && cfg.as_ref().is_some_and(|c| c.archive_directory.is_some()));
            leftover.set(cfg.as_ref().and_then(|c| c.archive_move_from.clone()));
        }
    });

    // target: the new folder (None = default); retry_from: re-run a partial move
    let mut start = move |target: Option<String>, retry_from: Option<String>| {
        moving.set(true);
        spawn(async move {
            let result = match &retry_from {
                Some(from) => api::retry_archive_move(from).await,
                None => api::set_archive_directory(target.as_deref()).await,
            };
            moving.set(false);
            match result {
                Ok(report) => {
                    let severity = if report.failed.is_empty() {
                        ToastSeverity::Success
                    } else {
                        ToastSeverity::Normal
                    };
                    toast.show(summary(&report), severity);
                    leftover.set((!report.failed.is_empty()).then(|| report.from.clone()));
                    if retry_from.is_none() {
                        is_custom.set(target.is_some());
                    }
                    folder.set(api::get_archive_directory().await.unwrap_or_default());
                }
                Err(err) => toast.show(format!("Couldn't move the archive: {err}"), ToastSeverity::Normal),
            }
        });
    };

    let busy = moving();
    rsx! {
        span { class: "library-retain-title", "Archive Folder" }
        div { class: "directory-picker",
            div { class: "directory-display",
                i { class: "fa-solid fa-box-archive" }
                span { class: "directory-path",
                    if let Some(env) = env_name() { "{env} Environment Folder" }
                    else if is_custom() { "{folder}" } else { "Default (BARAS Config Folder)" }
                }
            }
            if env_name().is_none() {
            button {
                class: "btn btn-primary btn-browse",
                disabled: busy,
                onclick: move |_| {
                    spawn(async move {
                        if let Some(path) = api::pick_archive_directory().await {
                            start(Some(path), None);
                        }
                    });
                },
                i { class: "fa-solid fa-folder-open" }
                if busy { " Moving archives…" } else { " Browse" }
            }
            if is_custom() {
                button {
                    class: "btn btn-sm",
                    disabled: busy,
                    onclick: move |_| start(None, None),
                    "Default"
                }
            }
            }
        }
        if let Some(from) = leftover() {
            div { class: "hint hint-warning",
                i { class: "fa-solid fa-triangle-exclamation" }
                span { "Some archives are still in {from}." }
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
