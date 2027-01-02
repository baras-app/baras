use baras_types::FolderProblem;
use dioxus::prelude::*;

use super::NO_DATA_HELP_URL;
use super::overlay_controls::HeaderOverlayControls;
use crate::api;
use crate::components::class_icons::{get_class_icon, get_role_icon};
use crate::components::{
    AlacrityPill, BossNotesMenu, OpTimerControl, ProfileSwitchGuard, ProfileSync, SessionStatusChip, ToastSeverity,
    use_parsely_upload, use_toast,
};
use crate::state::{Session, UiSessionStateStoreExt, use_session};
use crate::types::{MainTab, SessionInfo, Ui};

/// Below the tabs, on all of them
#[component]
pub(super) fn StatusRow(ui_state: Ui, profile_guard: ProfileSwitchGuard) -> Element {
    let session = use_session();
    rsx! {
        div { class: if session.is_historical() { "status-row historical" } else { "status-row" },
            div { class: "header-actions",
                HeaderOverlayControls { profile_guard }
            }
            div { class: "status-row-session",
                SessionBar { ui_state }
            }
        }
    }
}

#[component]
fn SessionBar(ui_state: Ui) -> Element {
    let session = use_session();
    let Session {
        info,
        folder_problem,
        live_tailing,
        active_file,
        ended,
        log_files,
        ..
    } = session;
    let enabled = use_context::<ProfileSync>().status.enabled;
    let selected_boss_id = use_signal(|| None::<String>);
    let open_settings = move |_| ui_state.active_tab().set(MainTab::Settings);

    let info = info();
    if let Some(info) = info.as_ref().filter(|info| info.missing_area) {
        return rsx! {
            div { class: "session-dashboard-bar",
                div { class: "dashboard-toggle-row dashboard-empty-state",
                    i { class: "fa-solid fa-triangle-exclamation dashboard-status-icon warning" }
                    if info.area_resume_pending {
                        span { class: "text-muted", "Log resumed after a disconnect: engage an NPC to restore the area, boss encounters and timers" }
                    } else {
                        span { class: "text-muted", "Incomplete log file: boss encounters and timers unavailable" }
                    }
                    StatusChip { prior: false }
                }
            }
        };
    }
    let Some(info) = info.filter(|info| info.player_name.as_ref().is_some_and(|name| !name.is_empty())) else {
        // A missing one is what the hints about combat logging and the log directory are for
        let is_folder_unreadable = folder_problem().is_some_and(|p| p != FolderProblem::Missing);
        return rsx! {
            div { class: "session-dashboard-bar",
                div { class: "dashboard-toggle-row dashboard-empty-state",
                    if !live_tailing() {
                        i { class: "fa-solid fa-spinner fa-spin dashboard-status-icon" }
                        span { class: "text-muted", "Loading file…" }
                    } else if is_folder_unreadable {
                        i { class: "fa-solid fa-triangle-exclamation dashboard-status-icon warning" }
                        span { class: "text-muted", "BARAS can't read the " }
                        span { class: "settings-link", onclick: open_settings, "log folder" }
                    } else if log_files.read().as_ref().is_none_or(Vec::is_empty) {
                        i { class: "fa-solid fa-triangle-exclamation dashboard-status-icon" }
                        span { class: "text-muted", "Ensure " }
                        span {
                            class: "settings-link",
                            onclick: move |_| {
                                spawn(api::open_url(NO_DATA_HELP_URL));
                            },
                            "combat logging is enabled"
                        }
                        span { class: "text-muted", " and " }
                        span { class: "settings-link", onclick: open_settings, "log directory is set" }
                    } else if (session.watching)() {
                        i { class: "fa-solid fa-hourglass-half dashboard-status-icon" }
                        span { class: "text-muted", "Waiting for player..." }
                    } else {
                        i { class: "fa-solid fa-inbox dashboard-status-icon" }
                        span { class: "text-muted", "No active session" }
                    }
                    StatusChip { prior: false }
                }
            }
        };
    };

    let time_text = session_time_text(session, &info);
    rsx! {
        div { class: if session.is_historical() { "session-dashboard-bar historical" } else { "session-dashboard-bar" },
            if info.character_mismatch {
                div { class: "session-mismatch-warning",
                    i { class: "fa-solid fa-triangle-exclamation" }
                    " This log file contains multiple characters. Data may be inaccurate: relog to start a new session."
                }
            }
            div { class: "dashboard-toggle-row",
                div { class: "dashboard-summary",
                    AlacrityPill {
                        player_name: info.player_name.clone(),
                        player_discipline: info.player_discipline.clone(),
                    }
                    OpTimerControl { live: live_tailing() }
                    if enabled.read().contains("notes") {
                        BossNotesMenu { selected_boss_id }
                    }
                    if !active_file.read().is_empty() {
                        UploadButtons { path: active_file() }
                    }
                    span { class: "dashboard-identity",
                        if let Some(icon) = info.role_icon.as_deref().and_then(get_role_icon) {
                            img { class: "dashboard-role-icon", src: *icon }
                        }
                        if let Some(icon) = info.class_icon.as_deref().and_then(get_class_icon) {
                            img { class: "dashboard-class-icon", src: *icon }
                        }
                        if let Some(name) = &info.player_name {
                            span { class: "dashboard-player-name", "{name}" }
                        }
                        if let Some(duration) = &info.duration_formatted {
                            span {
                                class: "session-duration-badge",
                                title: time_text.map(|t| format!("Session: {t}")).unwrap_or_default(),
                                i { class: "fa-regular fa-clock" }
                                " {duration}"
                            }
                        }
                    }
                    span { class: "header-controls-divider" }
                    StatusChip { prior: ended() || info.stale_session }
                }
            }
        }
    }
}

fn session_time_text(session: Session, info: &SessionInfo) -> Option<String> {
    use crate::display::{clock_iso, date_clock};
    let h12 = crate::display::clock_12h();
    let start = info.session_start.as_deref()?;
    Some(if (session.ended)() || info.stale_session {
        date_clock(h12, start)
    } else if (session.live_tailing)() {
        format!("since {}", clock_iso(h12, start, false))
    } else {
        match &info.session_end {
            Some(end) => format!("{} – {}", date_clock(h12, start), date_clock(h12, end)),
            None => date_clock(h12, start),
        }
    })
}

#[component]
fn StatusChip(prior: bool) -> Element {
    let session = use_session();
    let mut live_tailing = session.live_tailing;
    let mut toast = use_toast();
    let restart = move |_| {
        spawn(async move {
            match api::restart_watcher().await {
                Ok(()) => live_tailing.set(true),
                Err(err) => toast.show(
                    format!("Couldn't restart the log watcher: {err}"),
                    ToastSeverity::Normal,
                ),
            }
        });
    };
    let resume = move |_| {
        spawn(async move {
            if let Err(err) = api::resume_live_tailing().await {
                toast.show(format!("Failed to resume live tailing: {}", err), ToastSeverity::Normal);
            } else {
                live_tailing.set(true);
            }
        });
    };
    rsx! {
        SessionStatusChip {
            live_tailing: live_tailing(),
            watching: (session.watching)(),
            prior,
            on_restart: restart,
            on_resume: resume,
        }
    }
}

#[component]
fn UploadButtons(path: String) -> Element {
    let mut upload = use_parsely_upload();
    let log_files = use_session().log_files;
    let result = upload.file_results.read().get(&path).cloned().or_else(|| {
        let files = log_files.read();
        let link = files.as_ref()?.iter().find(|f| f.path == path)?.parsely.clone()?;
        Some((true, link))
    });
    rsx! {
        div { class: "session-upload-group",
            button {
                class: "btn btn-session-upload",
                title: "Upload session to Parsely",
                onclick: move |e| {
                    e.stop_propagation();
                    let filename = path.rsplit(['/', '\\']).next().unwrap_or("combat.txt").to_string();
                    upload.open_file(path.clone(), filename);
                },
                i { class: "fa-solid fa-cloud-arrow-up" }
            }
            match result {
                Some((true, url)) => rsx! {
                    button {
                        class: "btn btn-session-upload-result",
                        title: "Open in browser",
                        onclick: move |e| {
                            e.stop_propagation();
                            let url = url.clone();
                            spawn(async move { api::open_url(&url).await });
                        },
                        i { class: "fa-solid fa-external-link-alt" }
                    }
                },
                Some((false, error)) => rsx! {
                    span { class: "upload-error", title: "{error}",
                        i { class: "fa-solid fa-triangle-exclamation" }
                    }
                },
                None => rsx! {},
            }
        }
    }
}
