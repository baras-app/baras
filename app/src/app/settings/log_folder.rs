use baras_types::FolderProblem;
use dioxus::prelude::*;

use crate::state::{Config, use_config, use_session};

use super::onedrive_note::OneDriveNote;
use super::rows::{SettingsGroup, SwitchRow};
use crate::api;
use crate::components::use_toast;

/// "16.2 GB" from a megabyte up, "850.0 MB" below
fn size_label(bytes: u64) -> String {
    let mb = bytes as f64 / 1_000_000.0;
    if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1000.0)
    } else {
        format!("{mb:.1} MB")
    }
}

fn explained(problem: &FolderProblem) -> String {
    match problem {
        FolderProblem::Missing => {
            "BARAS can't find this folder. The game creates it once combat logging is on. If your logs are somewhere else, choose that folder with Change.".into()
        }
        FolderProblem::BlockedByMacos => {
            "macOS is blocking this folder. Choose it again with Change, or turn on Documents Folder for BARAS in System Settings > Privacy & Security > Files & Folders.".into()
        }
        FolderProblem::Unreadable(reason) => {
            format!("BARAS can't read this folder: {reason}. Check its permissions, or choose another one with Change.")
        }
    }
}

#[component]
pub(super) fn LogFolderSection() -> Element {
    let config = use_config().value;
    let session = use_session();
    let (is_watching, problem, files) = (session.watching, session.folder_problem, session.log_files);
    let toast = use_toast();
    let auto_scan = use_memo(move || config.read().auto_scan_history);
    let size = use_memo(move || files.read().iter().flatten().map(|file| file.file_size).sum::<u64>());
    let count = use_memo(move || files.read().as_ref().map_or(0, Vec::len));

    let dir = config.read().log_directory.clone();
    let noun = if count() == 1 { "log" } else { "logs" };
    let browse = move |_| {
        spawn(async move {
            let Some(path) = api::pick_log_directory().await else {
                return;
            };
            // Another folder starts the watcher by itself. Choosing the same one again lets macOS allow it
            if config.peek().log_directory == path {
                toast.ok(api::restart_watcher().await, "Couldn't restart the log watcher");
            } else {
                toast.ok(
                    api::patch_config(|cfg| cfg.log_directory = path).await,
                    "Failed to save settings",
                );
            }
        });
    };

    rsx! {
        SettingsGroup { id: "set-logs", title: "Log Folder",
            div { class: "app-settings-row",
                span { class: "app-settings-path",
                    if dir.is_empty() { "No folder selected" } else { "{dir}" }
                }
                button { class: "btn btn-sm", onclick: browse,
                    i { class: "fa-solid fa-folder-open" }
                    " Change"
                }
            }
            if let Some(problem) = problem() {
                div { class: "hint hint-warning",
                    i { class: "fa-solid fa-triangle-exclamation" }
                    span { {explained(&problem)} }
                }
            }
            p { class: "hint app-settings-status",
                if is_watching() && problem().is_none() {
                    span { class: "status-dot status-on" }
                    "Watching for new logs · "
                }
                "{count()} {noun}, {size_label(size())}"
            }
            SwitchRow {
                label: "Scan Log History Automatically",
                checked: auto_scan(),
                on_change: move |on: bool| {
                    Config::save("settings", move |cfg| cfg.auto_scan_history = on);
                },
            }
        }
        OneDriveNote { dir }
    }
}
