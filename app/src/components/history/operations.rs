//! Operations sub-tab: a rail of areas, the clears summary with the newest
//! runs, the selected area's run table, and the recap of a picked run.

use dioxus::prelude::*;

use baras_types::history::{BackfillEvent, PullFilter, RunSummary};

use super::Backfill;
use super::clears::{ClearsTable, summarize, tier_of};
use super::run_detail::RunDetailView;
use super::run_table::RunTable;
use super::scroll::{save_scroll, use_restore_scroll};
use super::toolbar::HistoryToolbar;
use crate::api;
use crate::components::toggle_switch::ToggleSwitch;
use crate::components::{ToastSeverity, use_toast};
use crate::types::UiSessionState;

const OPS_RAIL: &str = "hist-ops-rail";
const OPS_MAIN: &str = "hist-ops-main";

#[derive(Props, Clone, PartialEq)]
pub struct OperationsProps {
    pub european: bool,
    pub state: Signal<UiSessionState>,
    pub filter: Signal<PullFilter>,
    pub backfill: Backfill,
    /// The panel's scan bar, placed under this page's own view switch
    pub scan_bar: Element,
}

/// Rail key: (filename, first pull start_ms)
pub(super) type RunKey = (String, i64);

/// Runs listed under "Recent runs", and how many more "Show more" adds
const RECENT: usize = 20;

pub(super) fn key_of(r: &RunSummary) -> RunKey {
    (r.filename.clone(), r.start_ms)
}

/// Tag class shared with the Library's content chips
pub(super) fn tier_class(tier: &str) -> &'static str {
    match tier {
        "Master" => "lib-tag nim",
        "Veteran" => "lib-tag hm",
        "Story" => "lib-tag sm",
        _ => "lib-tag misc",
    }
}

/// "Master 8" / "8-man" when the tier is unknown
pub(super) fn tier_label(tier: &str, size: u8, raw: &str) -> String {
    match (tier, size) {
        ("", 0) => raw.to_string(),
        ("", n) => format!("{n}-man"),
        (t, 0) => t.to_string(),
        (t, n) => format!("{t} {n}"),
    }
}

/// Rail search: tags first, then operation, character and date
fn run_hit(r: &RunSummary, q: &str) -> bool {
    q.is_empty()
        || r.tags.iter().any(|t| t.to_lowercase().contains(q))
        || r.operation.to_lowercase().contains(q)
        || r.character.to_lowercase().contains(q)
        || r.started.starts_with(q)
}

/// Consecutive runs of the same operation become one rail section
fn group_by_operation<'a>(runs: &[&'a RunSummary]) -> Vec<(&'a str, Vec<&'a RunSummary>)> {
    let mut groups: Vec<(&'a str, Vec<&'a RunSummary>)> = Vec::new();
    for r in runs {
        match groups.iter_mut().find(|(op, _)| *op == r.operation) {
            Some((_, g)) => g.push(r),
            None => groups.push((&r.operation, vec![r])),
        }
    }
    groups
}

/// The run to show: the user's pick while it is still listed
fn effective(selected: Option<RunKey>, runs: &[&RunSummary]) -> Option<RunKey> {
    selected.filter(|k| runs.iter().any(|r| key_of(r) == *k))
}

#[component]
pub fn OperationsTab(props: OperationsProps) -> Element {
    let mut filter = props.filter;
    let mut toast = use_toast();
    let mut selected = use_signal(|| props.state.read().history.selected_run.clone());
    let mut search = use_signal(|| props.state.read().history.run_search.clone());
    // The area whose run table fills the main pane while no run is open
    let mut area = use_signal(|| props.state.read().history.run_area.clone());
    let mut recent = use_signal(|| RECENT);
    let mut state = props.state;
    use_effect(move || {
        let mut s = state.write();
        s.history.selected_run = selected.read().clone();
        s.history.run_search = search.read().clone();
        s.history.run_area = area.read().clone();
    });

    let mut list = use_resource(move || {
        let f = filter.read().clone();
        async move { api::get_operation_runs(&f).await.unwrap_or_default() }
    });
    let backfill = props.backfill;
    use_effect(move || {
        if matches!(*backfill.event.read(), Some(BackfillEvent::Done { .. })) {
            list.restart();
        }
    });
    // A pull just landed in a history file: the newest run may have grown or appeared
    use_effect(move || {
        if *backfill.history.read() > 0 {
            list.restart();
        }
    });

    let list_read = list.read();
    let loading = list_read.is_none();
    let runs: &[RunSummary] = list_read.as_ref().map(|l| l.runs.as_slice()).unwrap_or(&[]);
    let tags: &[String] = list_read.as_ref().map(|l| l.tags.as_slice()).unwrap_or(&[]);
    let query = search.read().to_lowercase();
    let visible: Vec<&RunSummary> = runs.iter().filter(|r| run_hit(r, &query)).collect();
    let clears = summarize(&visible);
    let current = effective(selected.read().clone(), &visible);
    // Keys the recap, so its sort, unsaved tag text and unfolded bosses
    // start fresh for each run
    let current_key = current.as_ref().map(|(f, ms)| format!("{f}:{ms}")).unwrap_or_default();
    let current_tier = current
        .as_ref()
        .and_then(|k| visible.iter().find(|r| key_of(r) == *k))
        .and_then(|r| tier_of(&clears, r))
        .cloned();
    // Where "back" leads: the open run's own area
    let current_area = current
        .as_ref()
        .and_then(|k| visible.iter().find(|r| key_of(r) == *k))
        .map(|r| r.operation.clone());
    let open_area = area.read().clone();
    let area_runs: Vec<RunSummary> = visible
        .iter()
        .filter(|r| Some(&r.operation) == open_area.as_ref())
        .map(|r| (*r).clone())
        .collect();

    // Reads signals, not render values, so it re-runs on selection and refresh
    let mut detail = use_resource(move || {
        let key = list.read().as_ref().and_then(|l| {
            let q = search.read().to_lowercase();
            let visible: Vec<&RunSummary> = l.runs.iter().filter(|r| run_hit(r, &q)).collect();
            effective(selected.read().clone(), &visible)
        });
        async move {
            let (filename, start_ms) = key?;
            api::get_operation_run(&filename, start_ms).await
        }
    });
    let known_tags = tags.to_vec();
    // The clears summary fills the main pane while no area or run is open
    let summary_open = current_area.is_none() && (open_area.is_none() || area_runs.is_empty());
    // Operations / Flashpoints / Uprisings, each split by operation
    let groups: Vec<(usize, Vec<(&str, Vec<&RunSummary>)>)> = (0..super::CONTENT_GROUPS.len())
        .map(|g| {
            let in_group: Vec<&RunSummary> = visible
                .iter()
                .copied()
                .filter(|r| super::content_group(!r.is_flashpoint, r.is_flashpoint, r.is_uprising) == g)
                .collect();
            (g, group_by_operation(&in_group))
        })
        .filter(|(_, ops)| !ops.is_empty())
        .collect();
    let closed_groups = use_signal(std::collections::HashSet::<usize>::new);
    use_restore_scroll(
        &[OPS_RAIL, OPS_MAIN],
        !loading && (current.is_none() || detail.read().is_some()),
    );

    let collapsed = props.state.read().history.sidebar_collapsed;
    rsx! {
        super::StatsViews { state: props.state,
            if !visible.is_empty() {
                button {
                    class: if summary_open { "btn btn-sm active" } else { "btn btn-sm" },
                    title: "Clears per operation and the newest runs",
                    onclick: move |_| {
                        area.set(None);
                        selected.set(None);
                    },
                    i { class: "fa-solid fa-table-list" }
                    " Clears Summary"
                }
            }
        }
        {props.scan_bar}
        div { class: "pull-history-body",
            aside { class: if collapsed { "explorer-sidebar collapsed" } else { "explorer-sidebar" },
                super::SidebarHeader { state: props.state, icon: "fa-solid fa-dungeon", title: "Runs" }
                if !collapsed {
                    HistoryToolbar { filter, runs: true }
                    div { class: "history-controls",
                        ToggleSwitch {
                            label: "Include Flashpoints",
                            class: "boss-filter-toggle",
                            checked: filter.read().flashpoints,
                            on_change: move |checked: bool| {
                                filter.write().flashpoints = checked;
                                // Remembered across restarts, like "Bosses Only"
                                spawn(async move {
                                    if let Err(err) = api::patch_config(|cfg| {
                                        cfg.raid_summaries_include_flashpoints = checked;
                                    }).await {
                                        toast.show(format!("Failed to save settings: {err}"), ToastSeverity::Normal);
                                    }
                                });
                            },
                        }
                    }
                    div { class: "sidebar-search",
                        input {
                            class: "search-input",
                            r#type: "text",
                            placeholder: "Search tags, operation, character…",
                            value: "{search}",
                            oninput: move |e| search.set(e.value()),
                        }
                    }
                    div { id: OPS_RAIL, class: "sidebar-encounter-list", onscroll: move |_| save_scroll(OPS_RAIL),
                        if !loading && visible.is_empty() {
                            div { class: "sidebar-empty",
                                i { class: "fa-solid fa-dungeon" }
                                p { "No operation runs" }
                                p { class: "hint", "Widen the filters, or re-scan your logs from the Logs tab." }
                            }
                        }
                        for (g, ops) in groups.iter() {
                            super::ContentGroupHeader { group: *g, count: ops.iter().map(|(_, runs)| runs.len()).sum::<usize>(), closed: closed_groups }
                            // A search opens every group so hits are visible
                            if !query.is_empty() || !closed_groups.read().contains(g) {
                                div { class: "sidebar-group-body",
                                    for (op, group) in ops.iter() {
                                        {
                                            let op_key = op.to_string();
                                            // The open run's area stays marked so the way back is visible
                                            let active = current_area.as_deref().or(open_area.as_deref()) == Some(*op);
                                            rsx! {
                                                div {
                                                    class: if active { "sidebar-encounter-item run-area selected" } else { "sidebar-encounter-item run-area" },
                                                    onclick: move |_| {
                                                        area.set(Some(op_key.clone()));
                                                        selected.set(None);
                                                    },
                                                    div { class: "encounter-main",
                                                        span { class: "encounter-name", "{op}" }
                                                        span { class: "section-count", "{group.len()}" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            section { id: OPS_MAIN, class: "pull-history-main", onscroll: move |_| save_scroll(OPS_MAIN),
                if let Some(op) = current_area {
                    div { class: "run-back",
                        button {
                            class: "btn btn-sm",
                            title: "Back to the {op} runs",
                            onclick: move |_| {
                                area.set(Some(op.clone()));
                                selected.set(None);
                            },
                            i { class: "fa-solid fa-chevron-left" }
                            " Return to Table"
                        }
                    }
                    {
                        rsx! {
                            RunDetailView {
                                key: "{current_key}",
                                detail,
                                european: props.european,
                                known_tags,
                                tier: current_tier,
                                on_change: move |_| {
                                    list.restart();
                                    detail.restart();
                                },
                            }
                        }
                    }
                } else if let Some(op) = open_area.filter(|_| !area_runs.is_empty()) {
                    div { class: "run-back",
                        button {
                            class: "btn btn-sm",
                            title: "Back to the clears summary",
                            onclick: move |_| area.set(None),
                            i { class: "fa-solid fa-chevron-left" }
                            " Return to Summary"
                        }
                    }
                    RunTable {
                        operation: op,
                        runs: area_runs,
                        clears: clears.clone(),
                        on_pick: move |k| selected.set(Some(k)),
                    }
                } else if !visible.is_empty() {
                    div { class: "clears-dash",
                        div { class: "clears-col",
                            ClearsTable {
                                rows: clears.clone(),
                                on_area: move |op| area.set(Some(op)),
                                on_pick: move |k| selected.set(Some(k)),
                            }
                        }
                        div { class: "clears-col",
                            RunTable {
                                operation: "Recent Runs",
                                runs: visible.iter().take(recent()).map(|r| (*r).clone()).collect::<Vec<_>>(),
                                clears,
                                show_operation: true,
                                on_pick: move |k| selected.set(Some(k)),
                            }
                            if visible.len() > recent() {
                                button {
                                    class: "btn btn-sm clears-more",
                                    onclick: move |_| recent += RECENT,
                                    i { class: "fa-solid fa-chevron-down" }
                                    " Show More ({visible.len() - recent()} Left)"
                                }
                            }
                        }
                    }
                } else if !loading {
                    div { class: "sidebar-empty",
                        p { "No runs under these filters" }
                    }
                }
            }
        }
    }
}
