//! Settings → Log Folder: where the combat logs are, whether they're watched,
//! and whether new ones are scanned into the statistics at startup.

use dioxus::prelude::*;

use super::super::helpers::save_setting;
use super::onedrive_note::OneDriveNote;
use super::rows::{SettingRow, SettingsGroup, SwitchRow};
use crate::api;
use crate::components::{ToastSeverity, use_toast};
use crate::types::AppConfig;

/// "16.2 GB" from a megabyte up, "850.0 MB" below
fn size_label(bytes: u64) -> String {
    let mb = bytes as f64 / 1_000_000.0;
    if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1000.0)
    } else {
        format!("{mb:.1} MB")
    }
}

#[component]
pub(super) fn LogFolderSection(
    config: Signal<AppConfig>,
    mut log_directory: Signal<String>,
    mut is_watching: Signal<bool>,
) -> Element {
    let mut toast = use_toast();
    let mut size = use_signal(|| 0u64);
    let mut count = use_signal(|| 0usize);
    let mut auto_scan = use_signal(|| config.read().auto_scan_history);
    use_future(move || async move {
        size.set(api::get_log_directory_size().await);
        count.set(api::get_log_file_count().await);
    });

    let dir = log_directory();
    let browse = move |_| {
        spawn(async move {
            let Some(path) = api::pick_log_directory().await else {
                return;
            };
            log_directory.set(path.clone());
            let Some(mut cfg) = api::get_config().await else { return };
            cfg.log_directory = path;
            if let Err(err) = api::update_config(&cfg).await {
                toast.show(format!("Failed to save settings: {err}"), ToastSeverity::Normal);
                return;
            }
            // Restart the watcher and rebuild the index for the new folder
            if let Err(err) = api::restart_watcher().await {
                toast.show(
                    format!("Couldn't restart the log watcher: {err}"),
                    ToastSeverity::Normal,
                );
            }
            api::refresh_log_index().await;
            is_watching.set(true);
            size.set(api::get_log_directory_size().await);
            count.set(api::get_log_file_count().await);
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
            SettingRow {
                label: if is_watching() { "Watching for New Logs" } else { "Not Watching" },
                hint: format!("{} {}, {}", count(), if count() == 1 { "log" } else { "logs" }, size_label(size())),
                if is_watching() {
                    span { class: "status-dot status-on" }
                }
            }
            SwitchRow {
                label: "Scan New Logs at Startup",
                hint: "Adds them to Statistics without opening each one",
                checked: auto_scan(),
                on_change: move |on: bool| {
                    auto_scan.set(on);
                    save_setting("settings", move |cfg| cfg.auto_scan_history = on);
                },
            }
        }
        OneDriveNote { dir }
    }
}
