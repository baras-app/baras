//! History views: Boss Statistics (Overview), Raid Summaries (Operations),
//! Log Management (Library) and PvP Statistics, each a main tab of its own.
//!
//! One shell with the shared filter (rendered by each view in its sidebar)
//! and the backfill listener every view reads. Each view fetches its own
//! data lazily; the backend keeps every index, this module only ever holds
//! compact rows.

mod boss_splash;
mod challenge_bests;
mod challenge_table;
mod charts;
mod clears;
mod disciplines;
mod dummy;
mod dummy_chart;
mod heatmap;
mod library;
mod library_cleanup;
mod library_meta;
mod operations;
mod overview;
mod pvp;
mod pvp_bests;
mod pvp_boards;
mod pvp_person;
mod pvp_table;
mod pvp_trends;
mod pvp_winrate;
mod pvp_zoom;
mod run_detail;
mod run_players;
mod run_table;
mod run_timeline;
pub mod scroll;
mod stat_tabs;
mod toolbar;

use dioxus::prelude::*;

use baras_types::history::{BackfillEvent, CleanupEvent, HistoryStatus, HistorySubTab, PullFilter};

use crate::api;
use crate::components::toast::ToastManager;
use crate::components::{ToastSeverity, use_toast};
use crate::types::{MainTab, UiSessionState};

pub(crate) use charts::{axis_text, chart_tooltip, grid_lines, legend_text};
use dummy::DummyTab;
pub(crate) use heatmap::day_of;
use library::LibraryTab;
use operations::OperationsTab;
use overview::OverviewTab;
pub(crate) use overview::short_ts;
use pvp::PvpTab;
pub(crate) use run_table::day_label;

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

    // Initialized from the cached state, synced back one way (see data_explorer.rs)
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
                "Re-scan canceled; logs already scanned kept their history".to_string()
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
    // The bar earns its space only while a scan runs, when there is no
    // history at all, or when some history is out of date (an older store
    // version gets numbers wrong that the views already show, e.g. every
    // warzone counting as full). A few logs merely missing from the
    // statistics are the Library's business, not a banner on every view.
    let needs_scan = status
        .read()
        .as_ref()
        .is_some_and(|s| s.stale > 0 || (s.pulls == 0 && s.unscanned > 0));

    let tab = props.view;
    let scan_bar = rsx! {
        if tab != HistorySubTab::Library && (backfill.running() || needs_scan) {
            ScanBar { backfill, status }
        }
    };
    rsx! {
        div { class: "history-panel",
            // Raid Summaries renders the row (and the scan bar under it)
            // itself: it adds its own button to the row
            if !matches!(tab, HistorySubTab::Library | HistorySubTab::Operations) {
                StatsViews { state: props.state }
                {scan_bar.clone()}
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
                        scan_bar,
                    }
                },
                HistorySubTab::Library => rsx! {
                    LibraryTab { state: props.state, backfill, cleanup, status }
                },
                HistorySubTab::Pvp => rsx! {
                    PvpTab { european: props.european, backfill, state: props.state }
                },
                HistorySubTab::Dummy => rsx! {
                    DummyTab { european: props.european, backfill, state: props.state }
                },
            }
        }
    }
}

/// The statistics views: icon, tooltip, and the name on the switch
const STATS_VIEWS: [(MainTab, &str, &str, &str); 4] = [
    (
        MainTab::BossStats,
        "fa-solid fa-chart-column",
        "One boss across every log",
        "Boss Statistics",
    ),
    (
        MainTab::RaidSummaries,
        "fa-solid fa-dungeon",
        "Operation runs, clears and times",
        "Raid Summaries",
    ),
    (
        MainTab::PvpStats,
        "fa-solid fa-crosshairs",
        "Warzone and arena record, kills and deaths, trends",
        "PvP Statistics",
    ),
    (
        MainTab::DummyStats,
        "fa-solid fa-bullseye",
        "Training dummy kills by discipline",
        "Dummy Parses",
    ),
];

/// Top row of every statistics page: the switch between the four views, all
/// in sight and one click apart, then any actions the page adds (`children`).
/// The lit view is the page's heading.
#[component]
pub(super) fn StatsViews(state: Signal<UiSessionState>, children: Element) -> Element {
    let mut state = state;
    let active = state.read().active_tab;
    rsx! {
        div { class: "stats-head",
            div { class: "filter-pills stats-views",
                for (tab, icon, tip, label) in STATS_VIEWS {
                    button {
                        class: if tab == active { "seg active" } else { "seg" },
                        title: tip,
                        onclick: move |_| state.write().active_tab = tab,
                        i { class: icon }
                        " {label}"
                    }
                }
            }
            {children}
        }
    }
}

/// One line under the toolbar while a scan runs, when nothing has been
/// scanned yet, or when history is out of date, with the scan controls the
/// Library has.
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
                span {
                    if s.stale > 0 { "{what}; scan them to bring these statistics up to date." } else { "{what}; scan them to fill in these statistics." }
                }
                button { class: "btn btn-xs", onclick: move |_| backfill.start(true), i { class: "fa-solid fa-rotate" } " Scan Now" }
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
pub(super) const CONTENT_GROUPS: [(&str, &str); 4] = [
    ("Operations", "fa-solid fa-dungeon"),
    ("Flashpoints", "fa-solid fa-route"),
    ("Uprisings", "fa-solid fa-hand-fist"),
    ("Other", "fa-solid fa-ellipsis"),
];

/// Index into `CONTENT_GROUPS`
pub(super) fn content_group(is_operation: bool, is_flashpoint: bool, is_uprising: bool) -> usize {
    if is_operation {
        0
    } else if is_uprising {
        2
    } else if is_flashpoint {
        1
    } else {
        3
    }
}

/// Top-level sidebar header (Operations / Flashpoints / Uprisings / Other); open by default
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
