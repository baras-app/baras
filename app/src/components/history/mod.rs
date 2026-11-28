//! History views: Boss Statistics (Overview), Raid Summaries (Operations),
//! Log Management (Library) and PvP Statistics, each a main tab of its own.
//!
//! One shell with the shared filter (rendered by each view in its sidebar)
//! and the backfill listener every view reads. Each view fetches its own
//! data lazily; the backend keeps every index, this module only ever holds
//! compact rows.

mod charts;
mod clears;
mod disciplines;
mod dummy;
mod dummy_chart;
mod heatmap;
mod library;
mod library_cleanup;
mod library_meta;
mod library_rules;
mod operations;
mod overview;
mod pvp;
mod run_detail;
pub mod scroll;
mod toolbar;

use dioxus::prelude::*;

use baras_types::history::{BackfillEvent, CleanupEvent, HistoryStatus, HistorySubTab, PullFilter};

use crate::api;
use crate::components::toast::ToastManager;
use crate::components::{ToastSeverity, use_toast};
use crate::types::{MainTab, UiSessionState};

pub use library_rules::CleanupRules;

use dummy::DummyTab;
use library::LibraryTab;
use operations::OperationsTab;
use overview::OverviewTab;
use pvp::PvpTab;

#[derive(Props, Clone, PartialEq)]
pub struct HistoryPanelProps {
    pub european: bool,
    /// Filters and selection persist here across tab switches
    pub state: Signal<UiSessionState>,
    /// Which view the active main tab maps to
    pub view: HistorySubTab,
}

/// Backfill progress shared by both tabs; `None` = idle.
#[derive(Clone, Copy)]
pub struct Backfill {
    pub event: Signal<Option<BackfillEvent>>,
    /// Bumped whenever the backend writes a history file (a live pull just
    /// ended, or a log finished parsing); views refetch on it
    pub history: Signal<u32>,
    toast: ToastManager,
}

/// Props equality: the signal handle is what matters; the toast manager is global.
impl PartialEq for Backfill {
    fn eq(&self, other: &Self) -> bool {
        self.event == other.event
    }
}

impl Backfill {
    pub fn running(&self) -> bool {
        matches!(*self.event.read(), Some(BackfillEvent::Progress { .. }))
    }

    /// Kick off a backfill; the worker's progress lands in `event`.
    pub fn start(&self, stale_only: bool) {
        let mut event = self.event;
        let mut toast = self.toast;
        spawn(async move {
            match api::start_history_backfill(stale_only).await {
                Ok(()) => event.set(Some(BackfillEvent::Progress {
                    current: 0,
                    total: 0,
                    file: String::new(),
                    pulls: 0,
                    skipped: false,
                })),
                Err(err) => toast.show(format!("Backfill failed to start: {err}"), ToastSeverity::Normal),
            }
        });
    }

    /// Stop a running backfill; the backend answers with `Done { cancelled: true }`.
    pub fn cancel(&self) {
        let mut toast = self.toast;
        spawn(async move {
            if let Err(err) = api::cancel_history_backfill().await {
                toast.show(format!("Could not cancel: {err}"), ToastSeverity::Normal);
            }
        });
    }
}

#[component]
pub fn HistoryPanel(props: HistoryPanelProps) -> Element {
    let mut toast = use_toast();

    // Initialised from the cached state, synced back one way (see data_explorer.rs)
    let filter: Signal<PullFilter> = use_signal(|| props.state.read().history.filter.clone());
    let mut state = props.state;
    use_effect(move || {
        state.write().history.filter = filter.read().clone();
    });

    // Tauri callbacks run outside the Dioxus runtime, so the listener only
    // writes the signal; the toast happens in the effect below.
    let backfill = Backfill {
        event: use_signal(|| None::<BackfillEvent>),
        history: use_signal(|| 0u32),
        toast,
    };
    let mut version = backfill.history;
    api::use_tauri_event("history-updated", move |_| {
        let _ = version.try_write().map(|mut w| *w += 1);
    });
    let mut event = backfill.event;
    api::use_tauri_payload("history-backfill", move |parsed: BackfillEvent| {
        let _ = event.try_write().map(|mut w| *w = Some(parsed));
    });
    use_effect(move || {
        if let Some(BackfillEvent::Done {
            pulls,
            logs,
            failed,
            skipped,
            cancelled,
            ..
        }) = *backfill.event.read()
        {
            let msg = if cancelled {
                "Re-scan cancelled; logs already scanned kept their history".to_string()
            } else {
                format!(
                    "Re-scan complete: {pulls} pulls across {logs} logs, {skipped} already current, {failed} failed"
                )
            };
            toast.show(msg, ToastSeverity::Info);
        }
    });

    // Cleanup progress (startup or on demand) for Log Management, same shape
    let mut cleanup: Signal<Option<CleanupEvent>> = use_signal(|| None);
    api::use_tauri_payload("log-cleanup", move |parsed: CleanupEvent| {
        let _ = cleanup.try_write().map(|mut w| *w = Some(parsed));
    });
    use_effect(move || {
        if let Some(CleanupEvent::Done { report: r }) = &*cleanup.read() {
            let failed = if r.failed.is_empty() {
                String::new()
            } else {
                format!(", {} failed", r.failed.len())
            };
            toast.show(
                format!(
                    "Archived {} and deleted {} logs, freed {}{failed}",
                    r.archived,
                    r.deleted,
                    library::fmt_bytes(r.bytes_freed)
                ),
                ToastSeverity::Info,
            );
        }
    });

    // Scan bar on the analysis views: logs with no or outdated history, and progress while scanning
    let mut status = use_resource(|| async move { api::get_history_status().await.unwrap_or_default() });
    use_effect(move || {
        if matches!(*backfill.event.read(), Some(BackfillEvent::Done { .. })) {
            status.restart();
        }
    });
    // The bar earns its space only while a scan runs or when there is no
    // history at all; a few logs missing from the statistics are the
    // Library's business, not a banner on every view
    let no_history = status
        .read()
        .as_ref()
        .is_some_and(|s| s.pulls == 0 && s.stale + s.unscanned > 0);

    let tab = props.view;
    rsx! {
        div { class: "history-panel",
            // Raid Summaries renders the row itself: it adds its own button to it
            if !matches!(tab, HistorySubTab::Library | HistorySubTab::Operations) {
                StatsViews { state: props.state }
            }
            if tab != HistorySubTab::Library && (backfill.running() || no_history) {
                ScanBar { backfill, status }
            }
            match tab {
                HistorySubTab::Overview => rsx! {
                    OverviewTab {
                        european: props.european,
                        state: props.state,
                        filter,
                        backfill,
                    }
                },
                HistorySubTab::Operations => rsx! {
                    OperationsTab {
                        european: props.european,
                        state: props.state,
                        filter,
                        backfill,
                    }
                },
                HistorySubTab::Library => rsx! {
                    LibraryTab { state: props.state, backfill, cleanup, status }
                },
                HistorySubTab::Pvp => rsx! {
                    PvpTab { european: props.european, backfill }
                },
                HistorySubTab::Dummy => rsx! {
                    DummyTab { european: props.european, backfill }
                },
            }
        }
    }
}

/// The statistics views: icon, page title, and the short name on the switch
const STATS_VIEWS: [(MainTab, &str, &str, &str); 4] = [
    (
        MainTab::BossStats,
        "fa-solid fa-chart-column",
        "Boss Statistics",
        "Bosses",
    ),
    (
        MainTab::RaidSummaries,
        "fa-solid fa-dungeon",
        "Raid Summaries",
        "Raid Summaries",
    ),
    (MainTab::PvpStats, "fa-solid fa-crosshairs", "PvP Statistics", "PvP"),
    (
        MainTab::DummyStats,
        "fa-solid fa-bullseye",
        "Dummy Parses",
        "Dummy Parses",
    ),
];

/// Top row of every statistics page: its title on the left with any actions
/// the page adds (`children`), and on the right the switch between the four
/// views, all in sight and one click apart
#[component]
pub(super) fn StatsViews(state: Signal<UiSessionState>, children: Element) -> Element {
    let mut state = state;
    let active = state.read().active_tab;
    let (_, icon, title, _) = STATS_VIEWS
        .into_iter()
        .find(|(tab, ..)| *tab == active)
        .unwrap_or(STATS_VIEWS[0]);
    rsx! {
        div { class: "stats-head",
            div { class: "stats-head-left",
                h2 { class: "stats-title",
                    i { class: icon }
                    " {title}"
                }
                {children}
            }
            div { class: "filter-pills stats-views",
                for (tab, icon, title, label) in STATS_VIEWS {
                    button {
                        class: if tab == active { "seg active" } else { "seg" },
                        title: title,
                        onclick: move |_| state.write().active_tab = tab,
                        i { class: icon }
                        " {label}"
                    }
                }
            }
        }
    }
}

/// One line under the toolbar while a scan runs, or when nothing has been
/// scanned yet, with the scan controls the Library has.
#[component]
fn ScanBar(backfill: Backfill, status: Resource<HistoryStatus>) -> Element {
    let read = status.read();
    let s = read.as_ref().cloned().unwrap_or_default();
    let what = match (s.unscanned, s.stale) {
        (0, n) => format!("{n} logs have out-of-date history"),
        (n, 0) => format!("{n} logs have not been scanned yet"),
        (u, st) => format!("{u} logs not scanned yet, {st} out of date"),
    };
    rsx! {
        div { class: "history-scan-bar",
            if let Some(BackfillEvent::Progress { current, total, file, .. }) = backfill.event.read().as_ref() {
                i { class: "fa-solid fa-spinner fa-spin" }
                span {
                    if *total > 0 { "Scanning {current}/{total} · {file}" } else { "Starting scan…" }
                }
                button { class: "btn btn-xs btn-ghost", onclick: move |_| backfill.cancel(), i { class: "fa-solid fa-stop" } " Cancel" }
            } else {
                i { class: "fa-solid fa-circle-info" }
                span { "{what}; scan them to fill in these statistics." }
                button { class: "btn btn-xs", onclick: move |_| backfill.start(true), i { class: "fa-solid fa-rotate" } " Scan now" }
            }
        }
    }
}

/// Sidebar header whose folded state is shared by Boss Statistics and Raid
/// Summaries and kept for the session.
#[component]
fn SidebarHeader(state: Signal<UiSessionState>, icon: &'static str, title: &'static str) -> Element {
    rsx! {
        crate::components::sidebar_header::SidebarHeader {
            icon,
            title,
            collapsed: state.read().history.sidebar_collapsed,
            on_toggle: move |_| {
                let mut s = state.write();
                s.history.sidebar_collapsed = !s.history.sidebar_collapsed;
            },
        }
    }
}

/// Sidebar top level, in display order
pub(super) const CONTENT_GROUPS: [(&str, &str); 3] = [
    ("Operations", "fa-solid fa-dungeon"),
    ("Flashpoints", "fa-solid fa-route"),
    ("Other", "fa-solid fa-ellipsis"),
];

/// Index into `CONTENT_GROUPS`
pub(super) fn content_group(is_operation: bool, is_flashpoint: bool) -> usize {
    if is_operation {
        0
    } else if is_flashpoint {
        1
    } else {
        2
    }
}

/// Top-level sidebar header (Operations / Flashpoints / Other); open by default
#[component]
fn ContentGroupHeader(group: usize, count: usize, closed: Signal<std::collections::HashSet<usize>>) -> Element {
    let (title, icon) = CONTENT_GROUPS[group];
    let is_closed = closed.read().contains(&group);
    let chevron = if is_closed {
        "fa-chevron-right"
    } else {
        "fa-chevron-down"
    };
    rsx! {
        div {
            class: "sidebar-group-header",
            onclick: move |_| {
                let mut set = closed.write();
                if !set.remove(&group) {
                    set.insert(group);
                }
            },
            i { class: "fa-solid {chevron} collapse-icon" }
            i { class: "{icon}" }
            span { "{title}" }
            span { class: "section-count", "{count}" }
        }
    }
}
