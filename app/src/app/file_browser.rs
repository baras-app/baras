use baras_types::FolderProblem;
use dioxus::prelude::*;

use super::NO_DATA_HELP_URL;
use crate::api;
use crate::components::history::scroll::use_paged;
use crate::components::toggle_switch::ToggleSwitch;
use crate::components::{use_file_opener, use_parsely_upload};
use crate::state::{Config, UiSessionStateStoreExt, use_config, use_session};
use crate::types::{AreaVisitInfo, LogFileInfo, MainTab, Ui};

const FILE_LIST: &str = "file-browser-list";
const SMALL: u64 = 1024 * 1024;

/// Always mounted, so that the filter is still there when it opens again
#[component]
pub(super) fn FileBrowser(mut open: Signal<bool>, ui_state: Ui) -> Element {
    let session = use_session();
    let files = session.log_files;
    let config = use_config().value;
    let hide_small = use_memo(move || config.read().hide_small_log_files);
    let mut filter = use_signal(String::new);
    // Hundreds of rows built in one go held up the drawer's first paint past its slide-in
    let paged = use_paged("");
    let paged_key = move || format!("{}|{}", filter().to_lowercase(), hide_small());
    let mut open_settings = move || {
        open.set(false);
        ui_state.active_tab().set(MainTab::Settings);
    };

    if !open() {
        return rsx! {};
    }
    rsx! {
        section { class: "drawer file-browser-drawer",
            div { class: "file-browser-header",
                div { class: "file-browser-header-top",
                    h3 {
                        i { class: "fa-solid fa-folder-open" }
                        " Log Files"
                    }
                    ToggleSwitch {
                        label: "Hide <1MB",
                        class: "file-browser-filter-toggle",
                        title: "Hide files smaller than 1MB",
                        checked: hide_small(),
                        on_change: move |checked: bool| {
                            Config::save("settings", move |cfg| cfg.hide_small_log_files = checked);
                        },
                    }
                    button {
                        class: "btn btn-close",
                        title: "Close (Esc)",
                        "data-esc-close": true,
                        onclick: move |_| open.set(false),
                        i { class: "fa-solid fa-xmark" }
                    }
                }
                div { class: "file-browser-search-wrap",
                    input {
                        class: "file-browser-search",
                        r#type: "text",
                        title: "Comma = AND. Besides names and dates: nim, hm, sm, fp, pvp, arena, warzone, dc",
                        placeholder: "Filter by name, date, day, area or tag (comma = AND, e.g. \"ToonName,Dxun\")...",
                        value: "{filter}",
                        oninput: move |e| filter.set(e.value()),
                    }
                    if !filter.read().is_empty() {
                        button {
                            class: "file-browser-search-clear",
                            title: "Clear filter",
                            onclick: move |_| filter.set(String::new()),
                            i { class: "fa-solid fa-xmark" }
                        }
                    }
                }
            }

            div {
                id: FILE_LIST,
                class: "file-browser-list",
                onscroll: move |_| {
                    paged.on_scroll(FILE_LIST, &paged_key(), files.read().as_ref().map_or(0, Vec::len));
                },
                match files.read().as_deref() {
                    None => rsx! {
                        div { class: "empty-state",
                            i { class: "fa-solid fa-spinner fa-spin" }
                            " Loading files…"
                        }
                    },
                    Some([]) if (session.folder_problem)().is_some_and(|p| p != FolderProblem::Missing) => rsx! {
                        div { class: "empty-state",
                            "BARAS can't read the "
                            span { class: "settings-link", onclick: move |_| open_settings(), "log folder" }
                        }
                    },
                    Some([]) => rsx! {
                        div { class: "empty-state",
                            "Ensure "
                            span {
                                class: "settings-link",
                                onclick: move |_| {
                                    spawn(api::open_url(NO_DATA_HELP_URL));
                                },
                                "combat logging is enabled"
                            }
                            " and "
                            span { class: "settings-link", onclick: move |_| open_settings(), "log directory is set" }
                        }
                    },
                    Some(files) => {
                        let text = filter.read().to_lowercase();
                        let terms: Vec<&str> = text.split(',').map(str::trim).filter(|t| !t.is_empty()).collect();
                        let mut found = files
                            .iter()
                            .filter(|f| !(hide_small() && f.file_size < SMALL) && matches_all(f, &terms))
                            .peekable();
                        rsx! {
                            if found.peek().is_none() {
                                div { class: "empty-state",
                                    if text.trim().is_empty() {
                                        "Every log is under 1MB: turn off \"Hide <1MB\" to see them"
                                    } else {
                                        "No logs match this filter"
                                    }
                                }
                            }
                            for file in found.take(paged.limit(&paged_key())) {
                                FileRow { file: file.clone(), browser_open: open }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn matches_all(file: &LogFileInfo, terms: &[&str]) -> bool {
    if terms.is_empty() {
        return true;
    }
    let name = file.character_name.as_deref().unwrap_or("").to_lowercase();
    let date = file.date.to_lowercase();
    let day = file.day_of_week.to_lowercase();
    terms.iter().all(|term| {
        // The badge tier counts as a keyword too ("pvp" covers both PvP tiers)
        let is_area = |area: &AreaVisitInfo| {
            let tier = area.difficulty_tier.as_deref();
            area.display.to_lowercase().contains(term)
                || area.area_name.to_lowercase().contains(term)
                || tier == Some(*term)
                || (*term == "pvp" && matches!(tier, Some("arena" | "warzone")))
        };
        name.contains(term)
            || date.contains(term)
            || day.contains(term)
            || file.areas.iter().flatten().any(is_area)
            || (matches!(*term, "dc" | "d/c") && !file.link.tags().is_empty())
    })
}

#[component]
fn FileRow(file: LogFileInfo, mut browser_open: Signal<bool>) -> Element {
    let opener = use_file_opener();
    let mut upload = use_parsely_upload();
    let is_current = *use_session().active_file.read() == file.path;
    let name = file.character_name.clone().unwrap_or_else(|| "Unknown".to_string());
    let size = if file.file_size >= SMALL {
        format!("{:.1}mb", file.file_size as f64 / SMALL as f64)
    } else {
        format!("{}kb", file.file_size / 1024)
    };
    let uploaded = upload.file_results.read().get(&file.path).cloned();
    let uploaded = uploaded.or_else(|| file.parsely.clone().map(|link| (true, link)));
    let (path, upload_path) = (file.path.clone(), file.path.clone());
    let upload_name = format!("{name} - {}", file.date);

    rsx! {
        div {
            class: match (file.is_empty, is_current) {
                (true, true) => "file-item empty current",
                (true, false) => "file-item empty",
                (false, true) => "file-item current",
                (false, false) => "file-item",
            },
            div { class: "file-info",
                span { class: "file-date",
                    "{file.date}"
                    if !file.day_of_week.is_empty() {
                        span { class: "file-day", " - {file.day_of_week}" }
                    }
                }
                div { class: "file-meta",
                    if file.in_cloud && file.character_name.is_none() {
                        span { class: "file-char", title: "Open it to download it and see whose log it is", "In iCloud" }
                    } else {
                        span { class: "file-char", "{name}" }
                    }
                    span { class: "file-sep", " • " }
                    span { class: "file-size", "{size}" }
                    for (label, tip) in file.link.tags() {
                        span { class: "file-dc", title: "{tip}", "{label}" }
                    }
                }
                FileAreas { areas: file.areas.unwrap_or_default() }
                // Failed upload this run; a link gets its own button
                if let Some((false, error)) = &uploaded {
                    span { class: "upload-status error", "{error}" }
                }
            }
            div { class: "file-actions",
                button {
                    class: "btn btn-open",
                    disabled: file.is_empty || opener.busy(),
                    onclick: move |_| {
                        browser_open.set(false);
                        opener.open(path.clone(), None);
                    },
                    i { class: "fa-solid fa-eye" }
                    " Open"
                }
                button {
                    class: "btn btn-upload",
                    disabled: file.is_empty,
                    title: "Upload to Parsely.io",
                    onclick: move |_| upload.open_file(upload_path.clone(), upload_name.clone()),
                    i { class: "fa-solid fa-cloud-arrow-up" }
                }
                if let Some((true, url)) = uploaded {
                    button {
                        class: "btn btn-upload",
                        title: "Open on Parsely: {url}",
                        onclick: move |_| {
                            let url = url.clone();
                            spawn(async move { api::open_url(&url).await });
                        },
                        i { class: "fa-solid fa-up-right-from-square" }
                    }
                }
            }
        }
    }
}

/// Only instances and PvP maps, not open world
#[component]
fn FileAreas(areas: Vec<AreaVisitInfo>) -> Element {
    const SHOWN: usize = 3;
    let is_instance = |area: &&AreaVisitInfo| !area.difficulty.is_empty() || area.difficulty_tier.is_some();
    let areas: Vec<_> = areas.iter().filter(is_instance).collect();
    if areas.is_empty() {
        return rsx! {};
    }
    rsx! {
        details { class: "file-areas",
            summary {
                for area in areas.iter().take(SHOWN) {
                    span { class: difficulty_class(area), "{area.display}" }
                }
                if areas.len() > SHOWN {
                    span { class: "area-tag area-more", "+{areas.len() - SHOWN} more" }
                }
            }
            if areas.len() > SHOWN {
                ul { class: "area-list",
                    for area in areas.iter() {
                        li { class: difficulty_class(area), "{area.display}" }
                    }
                }
            }
        }
    }
}

fn difficulty_class(area: &AreaVisitInfo) -> &'static str {
    match area.difficulty_tier.as_deref() {
        Some("arena" | "warzone") => "area-tag diff-pvp",
        Some("fp") => "area-tag diff-fp",
        Some("nim") => "area-tag diff-nim",
        Some("hm") => "area-tag diff-hm",
        Some("sm") => "area-tag diff-sm",
        _ => "area-tag",
    }
}
