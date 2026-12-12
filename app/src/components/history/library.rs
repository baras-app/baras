//! Log Management: every log (including archived ones) with its history and
//! metadata, the scan and cleanup actions, favorites and restore. The rules
//! behind the cleanup are on the Settings page (`app/settings/log_cleanup.rs`).

use crate::components::multi_select::{Entry, MultiSelect};
use crate::components::toggle_switch::ToggleSwitch;
use std::collections::HashSet;

use dioxus::prelude::*;

use baras_types::history::{BackfillEvent, CleanupEvent, ContentTag, HistoryStatus, LibraryRow, LogStatus};

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use super::Backfill;
use super::library_cleanup::LibraryActions;
use super::library_meta::{LogNoteCell, LogTagsCell, TAG_OPTIONS};
use super::scroll::{use_paged, use_restore_scroll};
use crate::api;
use crate::components::{ToastSeverity, use_file_opener, use_parsely_upload, use_toast};
use crate::types::UiSessionState;

const LIB_TABLE: &str = "hist-lib-table";

/// Content multi-select: one entry per tag, keyed by its label
fn tag_entries() -> Vec<Entry> {
    ContentTag::ALL
        .iter()
        .map(|t| (t.label().to_string(), vec![t.label().to_string()]))
        .collect()
}

pub fn fmt_bytes(b: u64) -> String {
    const MB: f64 = 1_048_576.0;
    let mb = b as f64 / MB;
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else if mb >= 10.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{mb:.1} MB")
    }
}

fn matches(row: &LibraryRow, tags: &[ContentTag], favorites_only: bool, search: &str) -> bool {
    let content_ok = tags.is_empty() || tags.iter().any(|t| row.content.contains(t));
    let search_ok = search.is_empty()
        || row.filename.to_lowercase().contains(search)
        || row
            .character
            .as_deref()
            .is_some_and(|c| c.to_lowercase().contains(search))
        || row.areas.iter().any(|a| a.to_lowercase().contains(search))
        || row
            .tags
            .iter()
            .chain(row.run_tags.iter())
            .any(|t| t.to_lowercase().contains(search))
        || row.note.to_lowercase().contains(search);
    content_ok && (!favorites_only || row.favorite) && search_ok
}

/// History missing or out of date: the next scan rewrites it
/// Totals for the stat cards over the listed rows
#[derive(Default)]
struct CardStats {
    bytes: u64,
    pulls: u32,
    pending: u32,
    archived: u32,
    archived_bytes: u64,
    archived_saved: u64,
}

fn needs_scan(status: LogStatus) -> bool {
    matches!(
        status,
        LogStatus::Stale | LogStatus::NoHistory | LogStatus::ArchivedStale
    )
}

const LOCATIONS: [&str; 2] = ["Current", "Archived"];

fn location_of(status: LogStatus) -> &'static str {
    LOCATIONS[usize::from(status.is_archived())]
}

pub(super) fn tag_class(t: ContentTag) -> &'static str {
    match t {
        ContentTag::MasterOps | ContentTag::MasterFlashpoint => "nim",
        ContentTag::VeteranOps | ContentTag::VeteranFlashpoint => "hm",
        ContentTag::StoryOps => "sm",
        ContentTag::Pvp => "pvp",
        ContentTag::WorldBoss => "wb",
        ContentTag::Dummy | ContentTag::Other | ContentTag::Empty => "misc",
    }
}

/// Status line for the Date cell's tooltip (the table has no status column)
fn status_text(status: LogStatus) -> &'static str {
    match status {
        LogStatus::Live => "Live: being tailed right now",
        LogStatus::Indexed => "Indexed: history is current",
        LogStatus::Stale => "Needs a re-scan: history is from an older version or older log bytes",
        LogStatus::NoHistory => "Not scanned, or nothing recordable",
        LogStatus::Archived => "Archived: compressed; restore to open",
        LogStatus::ArchivedStale => "Archived; its history is from an older version and the next scan refreshes it",
    }
}

#[component]
pub fn LibraryTab(
    state: Signal<UiSessionState>,
    backfill: Backfill,
    cleanup: Signal<Option<CleanupEvent>>,
    status: Resource<HistoryStatus>,
) -> Element {
    let mut toast = use_toast();
    let opener = use_file_opener();
    let mut uploader = use_parsely_upload();
    let mut rows = use_resource(|| async move { api::get_library().await.unwrap_or_default() });
    let mut status = status;
    // (path, filename) of the logs awaiting delete confirmation
    let mut confirm_delete = use_signal(|| None::<Vec<(String, String)>>);
    // Paths ticked for a bulk action
    let mut selected = use_signal(HashSet::<String>::new);
    // (filename, note cell) whose tag and note editors are mounted; every
    // other row shows plain text, so the table stays light
    let mut editing = use_signal(|| None::<(String, bool)>);
    use_effect(move || {
        if matches!(*backfill.event.read(), Some(BackfillEvent::Done { .. })) {
            rows.restart();
        }
    });
    use_effect(move || {
        if matches!(*cleanup.read(), Some(CleanupEvent::Done { .. })) {
            rows.restart();
            status.restart();
            selected.set(HashSet::new());
        }
    });
    // The upload modal announces a finished upload on the window and the
    // backend announces every log added or removed (cleanup, watcher). Both
    // callbacks run outside the Dioxus runtime, so they only bump a signal.
    let mut changes = use_signal(|| 0u32);
    let mut bump = move || {
        let _ = changes.try_write().map(|mut w| *w += 1);
    };
    let parsely_listener = use_hook(|| {
        let callback = Closure::<dyn FnMut()>::new(bump)
            .into_js_value()
            .unchecked_into::<js_sys::Function>();
        web_sys::window()?
            .add_event_listener_with_callback("parsely-upload-complete", &callback)
            .ok()?;
        Some(callback)
    });
    use_drop(move || {
        if let Some(callback) = &parsely_listener
            && let Some(window) = web_sys::window()
        {
            let _ = window.remove_event_listener_with_callback("parsely-upload-complete", callback);
        }
    });
    api::use_tauri_event("log-files-changed", move |_| bump());
    // Opening a historical log or resuming live tailing moves the pin
    api::use_tauri_event("session-updated", move |_| bump());
    use_effect(move || {
        if *changes.read() > 0 {
            rows.restart();
        }
    });

    // Filters live in the session state so a tab switch keeps them
    let mut search = use_signal(|| state.read().history.library_search.clone());
    let mut tags = use_signal(|| state.read().history.library_tags.clone());
    let mut favorites_only = use_signal(|| state.read().history.library_favorites);
    // Current and/or archived logs (empty = both), and only those awaiting a scan
    let mut locations = use_signal(Vec::<String>::new);
    let mut scan_only = use_signal(|| false);
    // Calendar pick: inclusive day bounds, or None for every day
    let mut day_range: Signal<Option<super::heatmap::DayRange>> = use_signal(|| None);
    let mut state = state;
    use_effect(move || {
        let mut s = state.write();
        s.history.library_search = search.read().clone();
        s.history.library_tags = tags.read().clone();
        s.history.library_favorites = *favorites_only.read();
    });

    let rows_read = rows.read();
    let all: &[LibraryRow] = rows_read.as_deref().unwrap_or(&[]);
    let loading = rows_read.is_none();
    use_restore_scroll(&[LIB_TABLE], !loading);

    // Every tag in use, for the tag inputs' completion list
    let mut known_tags: Vec<&str> = all
        .iter()
        .flat_map(|r| r.tags.iter().chain(r.run_tags.iter()))
        .map(String::as_str)
        .collect();
    known_tags.sort_unstable();
    known_tags.dedup();

    let q = search.read().to_lowercase();
    let picked_days = day_range.read().clone();
    // The calendar follows every filter but its own day pick, so the other
    // days stay there to click
    let filtered: Vec<&LibraryRow> = all
        .iter()
        .filter(|r| matches(r, &tags.read(), *favorites_only.read(), &q))
        .filter(|r| locations.read().is_empty() || locations.read().iter().any(|l| l == location_of(r.status)))
        .filter(|r| !*scan_only.read() || needs_scan(r.status))
        .collect();
    let day_stats = super::heatmap::day_stats(filtered.iter().copied());
    let visible: Vec<&LibraryRow> = filtered
        .into_iter()
        .filter(|r| {
            picked_days
                .as_ref()
                .is_none_or(|d| super::heatmap::in_range(&r.date, d))
        })
        .collect();
    // The cards total what the table lists, day pick included
    let mut stats = CardStats::default();
    for r in &visible {
        stats.bytes += r.size;
        stats.pulls += r.pulls;
        stats.pending += u32::from(needs_scan(r.status));
        if r.status.is_archived() {
            stats.archived += 1;
            stats.archived_bytes += r.size;
            // What compression saved, where the frame says
            stats.archived_saved += r.original_size.map_or(0, |o| o.saturating_sub(r.size));
        }
    }
    // Rows render a page at a time; a filter change starts over
    let page_key = format!(
        "{q}|{:?}|{}|{:?}|{:?}|{}",
        *tags.read(),
        *favorites_only.read(),
        picked_days,
        *locations.read(),
        *scan_only.read()
    );
    let paged = use_paged(&page_key);
    let limit = paged.limit(&page_key);
    let shown = visible.len().min(limit);
    let pinned_old = visible.len() > 1 && visible[0].open && visible[1].filename > visible[0].filename;
    let mut last_patch = None;
    let scroll_key = page_key.clone();
    let total = visible.len();

    // Bulk bar: what the ticked rows allow. Raw logs archive, archives
    // restore, anything but the open log deletes.
    let picked: Vec<&LibraryRow> = {
        let sel = selected.read();
        all.iter().filter(|r| sel.contains(&r.path)).collect()
    };
    let can_archive: Vec<String> = picked
        .iter()
        .filter(|r| !r.status.is_archived() && !r.open)
        .map(|r| r.path.clone())
        .collect();
    let can_restore: Vec<String> = picked
        .iter()
        .filter(|r| r.status.is_archived())
        .map(|r| r.filename.clone())
        .collect();
    let can_delete: Vec<(String, String)> = picked
        .iter()
        .filter(|r| !r.open)
        .map(|r| (r.path.clone(), r.filename.clone()))
        .collect();
    let all_visible_picked = !visible.is_empty() && visible.iter().all(|r| selected.read().contains(&r.path));
    let visible_paths: Vec<String> = visible.iter().map(|r| r.path.clone()).collect();
    let cleaning = matches!(*cleanup.read(), Some(CleanupEvent::Progress { .. }));
    let has_open = all.iter().any(|r| r.open);

    rsx! {
        div { class: "library",
            div { class: "library-top",
                super::heatmap::LogHeatmap { days: day_stats, selected: day_range }
                div { class: "history-cards library-stats",
                    div { class: "history-card",
                        div { class: "k", "Log Files" }
                        div { class: "v", "{total}" }
                        if stats.pending > 0 {
                            div { class: "sub warn", title: "Logs with no history yet, or history from an older version", "{stats.pending} need a scan" }
                        }
                    }
                    div { class: "history-card", div { class: "k", "Storage Used" }
                        div { class: "v", {fmt_bytes(stats.bytes)} }
                    }
                    div { class: "history-card", div { class: "k", "Archived" }
                        div { class: "v", "{stats.archived}" }
                        div { class: "sub",
                            {fmt_bytes(stats.archived_bytes)}
                            if stats.archived_saved > 0 { " · saved {fmt_bytes(stats.archived_saved)}" }
                        }
                    }
                    div { class: "history-card", div { class: "k", "Pulls Recorded" } div { class: "v", "{stats.pulls}" } }
                }
            }

            div { class: "library-actions",
                input {
                    class: "search-input",
                    r#type: "search",
                    placeholder: "Search file, character, area, tag",
                    value: "{search}",
                    oninput: move |e| search.set(e.value()),
                }
                MultiSelect {
                    any_label: "Any Content",
                    noun: "content types",
                    entries: tag_entries(),
                    picked: tags.read().iter().map(|t| t.label().to_string()).collect::<Vec<_>>(),
                    on_change: move |picked: Vec<String>| {
                        tags.set(ContentTag::ALL.iter().copied().filter(|t| picked.iter().any(|p| p == t.label())).collect());
                    },
                }
                MultiSelect {
                    any_label: "Current + Archived",
                    noun: "locations",
                    entries: LOCATIONS.iter().map(|l| (l.to_string(), vec![l.to_string()])).collect::<Vec<_>>(),
                    picked: locations.read().clone(),
                    on_change: move |picked: Vec<String>| locations.set(picked),
                }
                ToggleSwitch { label: "Favorites", checked: *favorites_only.read(), on_change: move |v| favorites_only.set(v) }
                ToggleSwitch { label: "Needs Scan", checked: *scan_only.read(), on_change: move |v| scan_only.set(v) }
                if let Some((from, to)) = picked_days.clone() {
                    span { class: "library-day-pick",
                        i { class: "fa-solid fa-calendar-day" }
                        if from == to { " {from}" } else { " {from} – {to}" }
                        button { class: "btn btn-xs btn-ghost", title: "Show every day again", onclick: move |_| day_range.set(None), i { class: "fa-solid fa-xmark" } }
                    }
                }
                if has_open {
                    button {
                        class: "btn btn-xs lib-jump-open",
                        title: "Clear the filters and scroll to the log that is open right now (always the first row)",
                        onclick: move |_| {
                            search.set(String::new());
                            tags.set(Vec::new());
                            favorites_only.set(false);
                            locations.set(Vec::new());
                            scan_only.set(false);
                            super::scroll::scroll_to_top(LIB_TABLE);
                        },
                        i { class: "fa-solid fa-location-crosshairs" }
                        " Focus Current"
                    }
                }
                if !picked.is_empty() {
                    div { class: "library-bulk",
                        span { class: "library-bulk-count", "{picked.len()} selected" }
                        button {
                            class: "btn btn-xs",
                            disabled: can_archive.is_empty() || cleaning,
                            title: "Compress the selected logs into the archive",
                            onclick: move |_| {
                                let paths = can_archive.clone();
                                spawn(async move {
                                    if let Err(err) = api::archive_logs(&paths).await {
                                        toast.show(format!("Archive failed: {err}"), ToastSeverity::Normal);
                                    }
                                });
                            },
                            i { class: "fa-solid fa-box-archive" }
                            " Archive {can_archive.len()}"
                        }
                        button {
                            class: "btn btn-xs",
                            disabled: can_restore.is_empty() || cleaning,
                            title: "Decompress the selected archives back into the log directory",
                            onclick: move |_| {
                                let names = can_restore.clone();
                                spawn(async move {
                                    let mut failed = 0;
                                    for name in &names {
                                        if api::restore_log(name).await.is_err() {
                                            failed += 1;
                                        }
                                    }
                                    let msg = if failed == 0 { format!("Restored {} logs", names.len()) } else { format!("Restored {} logs, {failed} failed", names.len() - failed) };
                                    toast.show(msg, if failed == 0 { ToastSeverity::Success } else { ToastSeverity::Normal });
                                    selected.set(HashSet::new());
                                    rows.restart();
                                });
                            },
                            i { class: "fa-solid fa-box-open" }
                            " Restore {can_restore.len()}"
                        }
                        button {
                            class: "btn btn-xs lib-delete",
                            disabled: can_delete.is_empty() || cleaning,
                            title: "Delete the selected logs and all of their data",
                            onclick: move |_| confirm_delete.set(Some(can_delete.clone())),
                            i { class: "fa-solid fa-trash" }
                            " Delete {can_delete.len()}"
                        }
                        button { class: "btn btn-xs btn-ghost", onclick: move |_| selected.set(HashSet::new()), "Clear" }
                    }
                }
                LibraryActions { state, backfill, cleanup, status, on_changed: move |_| rows.restart() }
            }

            datalist { id: TAG_OPTIONS,
                for t in known_tags.iter() {
                    option { value: "{t}" }
                }
            }

            div { id: LIB_TABLE, class: "pull-history-table-wrap", onscroll: move |_| paged.on_scroll(LIB_TABLE, &scroll_key, total),
                table { class: "pull-history-table library-table",
                    thead {
                        tr {
                            th { class: "library-pick",
                                input {
                                    r#type: "checkbox",
                                    title: "Select every listed log",
                                    checked: all_visible_picked,
                                    onchange: move |e| {
                                        let mut sel = selected.write();
                                        if e.checked() {
                                            sel.extend(visible_paths.iter().cloned());
                                        } else {
                                            for p in &visible_paths {
                                                sel.remove(p);
                                            }
                                        }
                                    },
                                }
                            }
                            th { "Date" }
                            th { "Character" }
                            th { "Server" }
                            th { "Size" }
                            th { "Content" }
                            th { "Parsely" }
                            th { "" }
                            th { "Tags" }
                            th { "Note" }
                        }
                    }
                    tbody {
                        if !loading && visible.is_empty() {
                            tr { td { colspan: "10", class: "library-empty", "No logs match." } }
                        }
                        for row in visible[..shown].iter() {
                            {
                                // A band above each patch's newest log. An older log opened
                                // from history is pinned first, out of date order: no band for it
                                let new_patch = Some(row.game_version.as_str())
                                    .filter(|v| !v.is_empty() && !(row.open && pinned_old))
                                    .filter(|v| last_patch.replace(*v) != Some(*v));
                                let status = status_text(row.status);
                                let area_names = row.areas.join(" · ");
                                let editor = editing.read().as_ref().filter(|(f, _)| *f == row.filename).map(|(_, note)| *note);
                                let (edit_tags, edit_note) = (row.filename.clone(), row.filename.clone());
                                let filename = row.filename.clone();
                                let favorite = row.favorite;
                                let path = row.path.clone();
                                let copy_path = row.path.clone();
                                let archived = row.status.is_archived();
                                let pick_path = row.path.clone();
                                let picked_row = selected.read().contains(&row.path);
                                let restore_name = row.filename.clone();
                                let (upload_path, upload_name) = (row.path.clone(), row.filename.clone());
                                let (delete_path, delete_name) = (row.path.clone(), row.filename.clone());
                                let open = row.open;
                                let row_class = match (picked_row, open, row.status == LogStatus::Live) {
                                    (true, ..) => "picked",
                                    (false, true, true) => "open live",
                                    (false, true, false) => "open",
                                    _ => "",
                                };
                                rsx! { Fragment { key: "{row.filename}",
                                    if let Some(v) = new_patch {
                                        tr { class: "run-day", td { colspan: "10", "Patch {v}" } }
                                    }
                                    tr { class: "{row_class}",
                                        td { class: "library-pick",
                                            input {
                                                r#type: "checkbox",
                                                checked: picked_row,
                                                onchange: move |e| {
                                                    let mut sel = selected.write();
                                                    if e.checked() { sel.insert(pick_path.clone()); } else { sel.remove(&pick_path); }
                                                },
                                            }
                                        }
                                        td { title: "{row.filename}\n{status}",
                                            "{row.date}"
                                            if archived {
                                                i { class: "fa-solid fa-box-archive lib-status-icon" }
                                            }
                                            if needs_scan(row.status) {
                                                i { class: "fa-solid fa-rotate lib-status-icon scan" }
                                            }
                                        }
                                        td { {row.character.clone().unwrap_or_else(|| "—".into())} }
                                        td { if row.server.is_empty() { "—" } else { "{row.server}" } }
                                        td { class: "num", {fmt_bytes(row.size)} }
                                        td { class: "library-areas", title: "{area_names}",
                                            if row.content.is_empty() {
                                                span { class: "pull-log-missing", "—" }
                                            }
                                            for t in row.content.iter() {
                                                span { class: "lib-tag {tag_class(*t)}", {t.label()} }
                                            }
                                            for (label, tip) in row.link.tags() {
                                                span { class: "lib-tag dc", title: "{tip}", "{label}" }
                                            }
                                            if !row.areas.is_empty() {
                                                span { class: "library-area-names", "{area_names}" }
                                            }
                                        }
                                        td { class: "library-parsely-cell",
                                            if let Some(link) = row.parsely.clone() {
                                                a { class: "library-parsely", href: "{link}", target: "_blank", title: "Open on Parsely", i { class: "fa-solid fa-up-right-from-square" } }
                                            } else if archived {
                                                span { class: "pull-log-missing", "—" }
                                            } else {
                                                if row.parsely_fights > 0 {
                                                    span { class: "library-parsely-count", title: "Fights with their own Parsely link", "{row.parsely_fights} fights" }
                                                }
                                                button {
                                                    class: "btn btn-xs btn-ghost",
                                                    title: "Upload this log to Parsely",
                                                    onclick: move |_| uploader.open_file(upload_path.clone(), upload_name.clone()),
                                                    i { class: "fa-solid fa-cloud-arrow-up" }
                                                }
                                            }
                                        }
                                        td { class: "library-row-actions",
                                            if archived {
                                                button {
                                                    class: "btn btn-xs btn-ghost",
                                                    title: "Restore to the log directory",
                                                    onclick: move |_| {
                                                        let filename = restore_name.clone();
                                                        spawn(async move {
                                                            match api::restore_log(&filename).await {
                                                                Ok(_) => rows.restart(),
                                                                Err(err) => toast.show(format!("Restore failed: {err}"), ToastSeverity::Normal),
                                                            }
                                                        });
                                                    },
                                                    i { class: "fa-solid fa-box-open" }
                                                }
                                            } else {
                                                button {
                                                    class: "btn btn-xs btn-ghost",
                                                    title: "Open in Encounter Analysis",
                                                    disabled: opener.busy(),
                                                    onclick: move |_| opener.open_in_analysis(path.clone()),
                                                    i { class: "fa-solid fa-magnifying-glass-chart" }
                                                }
                                            }
                                            button {
                                                class: "btn btn-xs btn-ghost",
                                                title: "Copy file path",
                                                onclick: move |_| {
                                                    crate::utils::copy_to_clipboard(&copy_path);
                                                    toast.show("Path copied", ToastSeverity::Success);
                                                },
                                                i { class: "fa-solid fa-copy" }
                                            }
                                            button {
                                                class: if favorite { "lib-star on" } else { "lib-star" },
                                                title: if favorite { "Favorite: never auto-deleted" } else { "Mark favorite" },
                                                onclick: move |_| {
                                                    let filename = filename.clone();
                                                    spawn(async move {
                                                        if api::set_log_favorite(&filename, !favorite).await.is_ok() {
                                                            rows.restart();
                                                        }
                                                    });
                                                },
                                                if favorite { "★" } else { "☆" }
                                            }
                                            button {
                                                class: "btn btn-xs btn-ghost lib-delete",
                                                title: if open { "The open log cannot be deleted" } else { "Delete this log and all of its data" },
                                                disabled: open,
                                                onclick: move |_| confirm_delete.set(Some(vec![(delete_path.clone(), delete_name.clone())])),
                                                i { class: "fa-solid fa-trash" }
                                            }
                                        }
                                        td {
                                            if let Some(note_focus) = editor {
                                                LogTagsCell {
                                                    filename: row.filename.clone(),
                                                    tags: row.tags.clone(),
                                                    run_tags: row.run_tags.clone(),
                                                    note: row.note.clone(),
                                                    focus: !note_focus,
                                                    on_change: move |_| rows.restart(),
                                                }
                                            } else {
                                                div { class: "library-tag-cell static", title: "Click to edit tags",
                                                    onclick: move |_| editing.set(Some((edit_tags.clone(), false))),
                                                    for t in row.tags.iter() {
                                                        span { class: "run-tag small", "{t}" }
                                                    }
                                                    for t in row.run_tags.iter().filter(|t| !row.tags.contains(*t)) {
                                                        span { class: "run-tag small muted", title: "Tag on a run in this log", "{t}" }
                                                    }
                                                    if row.tags.is_empty() {
                                                        span { class: "library-add-hint", "+ tag" }
                                                    }
                                                }
                                            }
                                        }
                                        td {
                                            if let Some(note_focus) = editor {
                                                LogNoteCell {
                                                    filename: row.filename.clone(),
                                                    tags: row.tags.clone(),
                                                    note: row.note.clone(),
                                                    focus: note_focus,
                                                    on_change: move |_| rows.restart(),
                                                }
                                            } else {
                                                div {
                                                    class: if row.note.is_empty() { "library-note static empty" } else { "library-note static" },
                                                    title: "{row.note}",
                                                    onclick: move |_| editing.set(Some((edit_note.clone(), true))),
                                                    if row.note.is_empty() { "Note…" } else { "{row.note}" }
                                                }
                                            }
                                        }
                                    }
                                } }
                            }
                        }
                        if shown < total {
                            tr {
                                td { colspan: "10", class: "library-empty",
                                    "{shown} of {total} shown · scroll for more "
                                    button { class: "btn btn-xs btn-ghost", onclick: move |_| paged.show_all(&page_key), "Show All" }
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(targets) = confirm_delete.read().clone() {
            div { class: "modal-overlay", onclick: move |_| confirm_delete.set(None),
                div { class: "modal-content library-cleanup", onclick: move |e| e.stop_propagation(),
                    div { class: "modal-header",
                        h3 { if targets.len() == 1 { "Delete Log" } else { "Delete {targets.len()} Logs" } }
                        button { title: "Close", class: "btn btn-xs btn-ghost", onclick: move |_| confirm_delete.set(None), i { class: "fa-solid fa-xmark" } }
                    }
                    div { class: "library-delete-body",
                        div { class: "library-preview warn",
                            if targets.len() == 1 {
                                strong { "{targets[0].1}" }
                                " The file, its pull history, tags, notes and Parsely links are removed. This cannot be undone."
                            } else {
                                strong { "{targets.len()} logs" }
                                " Each file, its pull history, tags, notes and Parsely links are removed. This cannot be undone."
                            }
                        }
                        if targets.len() > 1 {
                            div { class: "library-preview-list",
                                table { class: "pull-history-table",
                                    tbody {
                                        for (_, name) in targets.iter() {
                                            tr { key: "{name}", td { "{name}" } }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "modal-footer library-confirm-actions",
                        button { class: "btn btn-sm", onclick: move |_| confirm_delete.set(None), "Cancel" }
                        button {
                            class: "btn btn-sm btn-danger",
                            onclick: move |_| {
                                let paths: Vec<String> = targets.iter().map(|(p, _)| p.clone()).collect();
                                confirm_delete.set(None);
                                spawn(async move {
                                    match api::delete_logs(&paths).await {
                                        Ok(r) if r.failed.is_empty() => {
                                            toast.show(format!("Deleted {}, freed {}", r.deleted, fmt_bytes(r.bytes_freed)), ToastSeverity::Success);
                                            selected.set(HashSet::new());
                                            rows.restart();
                                            status.restart();
                                        }
                                        Ok(r) => {
                                            toast.show(format!("Deleted {}, {} could not be deleted", r.deleted, r.failed.len()), ToastSeverity::Normal);
                                            rows.restart();
                                        }
                                        Err(err) => toast.show(format!("Delete failed: {err}"), ToastSeverity::Normal),
                                    }
                                });
                            },
                            "Delete Permanently"
                        }
                    }
                }
            }
        }
    }
}
