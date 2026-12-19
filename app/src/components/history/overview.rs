//! Overview sub-tab: Operation → Boss tree, per-boss header cards and the
//! enriched pull table (result with HP %, deaths).

use dioxus::prelude::*;

use baras_types::formatting;
use baras_types::history::{BossNode, PullEnd, PullFilter, PullRow, PullSortKey as SortKey, difficulty_parts};

use super::Backfill;
use super::charts::{ChartPick, PullCharts};
use super::operations::{tier_class, tier_label};
use super::scroll::{save_scroll, use_paged, use_restore_scroll};
use super::stat_tabs::{StatTab, StatTabBar};
use super::toolbar::{HistoryToolbar, SubsetChips};
use crate::api;
use crate::components::PlayerName;
use crate::components::class_icons::{get_class_icon, get_role_icon};
use crate::components::use_file_opener;
use crate::types::UiSessionState;

const OV_RAIL: &str = "hist-ov-rail";
const OV_MAIN: &str = "hist-ov-main";
const OV_TABLE: &str = "hist-ov-table";

#[derive(Props, Clone, PartialEq)]
pub struct OverviewProps {
    pub european: bool,
    pub state: Signal<UiSessionState>,
    pub filter: Signal<PullFilter>,
    pub backfill: Backfill,
}

/// Tree selection: (operation, boss)
type BossKey = (String, String);

/// "2026-11-27 21:05" (or "9:05 PM" on the 12-hour clock)
pub(crate) fn short_ts(iso: &str) -> String {
    let date = iso.get(..10).unwrap_or(iso);
    format!(
        "{date} {}",
        crate::display::clock_iso(crate::display::clock_12h(), iso, false)
    )
}

/// The boss to show: the user's pick while it still exists under the filter
fn effective_selection(selected: Option<BossKey>, bosses: &[BossNode]) -> Option<BossKey> {
    selected.filter(|(op, boss)| bosses.iter().any(|n| n.operation == *op && n.boss == *boss))
}

/// Group consecutive nodes (already sorted by operation) into tree sections
pub(super) fn group_by_operation<'a>(bosses: impl Iterator<Item = &'a BossNode>) -> Vec<(&'a str, Vec<&'a BossNode>)> {
    let mut tree: Vec<(&'a str, Vec<&'a BossNode>)> = Vec::new();
    for node in bosses {
        match tree.last_mut() {
            Some((op, nodes)) if *op == node.operation => nodes.push(node),
            _ => tree.push((&node.operation, vec![node])),
        }
    }
    tree
}

/// Result badge: label and CSS class for one pull
pub(super) fn result_badge(row: &PullRow, eu: bool) -> (String, &'static str) {
    match row.end_reason {
        PullEnd::Kill => ("Kill".into(), "pull-result kill"),
        PullEnd::Wipe | PullEnd::Unknown => {
            let label = match row.boss_hp_pct {
                Some(pct) => format!("Wipe · {} %", formatting::format_decimal(pct, 1, eu)),
                None => "Wipe".into(),
            };
            (label, "pull-result wipe")
        }
        PullEnd::LeftCombat => {
            let label = match row.boss_hp_pct {
                Some(pct) => format!("Left Combat · {} %", formatting::format_decimal(pct, 1, eu)),
                None => "Left Combat".into(),
            };
            (label, "pull-result reset")
        }
        PullEnd::Loss => ("Loss".into(), "pull-result wipe"),
        PullEnd::Reset => ("Reset".into(), "pull-result reset"),
        PullEnd::LogEnd => ("Cut off".into(), "pull-result reset"),
    }
}

#[component]
pub fn OverviewTab(props: OverviewProps) -> Element {
    let eu = props.european;
    let filter = props.filter;
    let opener = use_file_opener();
    let compare = use_context::<crate::components::compare::CompareCtl>();

    let mut selected = use_signal(|| props.state.read().history.selected.clone());
    // Chart click → table narrowed to that pull or night; cleared with the boss
    let mut pick = use_signal(|| None::<ChartPick>);
    // Bottom section tab, kept while switching bosses and tabs
    let stat_tab = use_signal(|| props.state.read().history.stat_tab);
    use_effect(move || {
        let _ = selected.read();
        pick.set(None);
    });
    let mut expanded = use_signal(|| props.state.read().history.expanded.clone());
    let mut boss_search = use_signal(|| props.state.read().history.boss_search.clone());
    let mut sort_key = use_signal(|| props.state.read().history.sort_key);
    let mut sort_desc = use_signal(|| props.state.read().history.sort_desc);
    let mut state = props.state;
    use_effect(move || {
        let mut s = state.write();
        s.history.selected = selected.read().clone();
        s.history.expanded = expanded.read().clone();
        s.history.boss_search = boss_search.read().clone();
        s.history.sort_key = *sort_key.read();
        s.history.sort_desc = *sort_desc.read();
        s.history.stat_tab = *stat_tab.read();
    });

    let mut overview = use_resource(move || {
        let f = filter.read().clone();
        async move { api::get_pull_history_overview(&f).await.unwrap_or_default() }
    });
    // A finished re-scan changes every count
    let backfill = props.backfill;
    use_effect(move || {
        if matches!(
            *backfill.event.read(),
            Some(baras_types::history::BackfillEvent::Done { .. })
        ) {
            overview.restart();
        }
    });
    use_effect(move || {
        if *backfill.history.read() > 0 {
            overview.restart();
        }
    });

    let overview_read = overview.read();
    let loading = overview_read.is_none();
    let bosses: &[BossNode] = overview_read.as_ref().map(|o| o.bosses.as_slice()).unwrap_or(&[]);
    let search = boss_search.read().to_lowercase();
    let hits: Vec<&BossNode> = bosses
        .iter()
        .filter(|n| {
            search.is_empty() || n.boss.to_lowercase().contains(&search) || n.operation.to_lowercase().contains(&search)
        })
        .collect();
    // Operations / Flashpoints / Uprisings / Other, each an operation → boss tree
    let groups: Vec<(usize, Vec<(&str, Vec<&BossNode>)>)> = (0..super::CONTENT_GROUPS.len())
        .map(|g| {
            (
                g,
                group_by_operation(
                    hits.iter()
                        .copied()
                        .filter(|n| super::content_group(n.is_operation, n.is_flashpoint, n.is_uprising) == g),
                ),
            )
        })
        .filter(|(_, tree)| !tree.is_empty())
        .collect();
    let closed_groups = use_signal(std::collections::HashSet::<usize>::new);
    let current = effective_selection(selected.read().clone(), bosses);
    let current_node = current
        .as_ref()
        .and_then(|(op, boss)| bosses.iter().find(|n| n.operation == *op && n.boss == *boss));

    // Reads signals (not render-local values) so the resource re-runs on change
    let mut pulls = use_resource(move || {
        let key = overview
            .read()
            .as_ref()
            .and_then(|o| effective_selection(selected.read().clone(), &o.bosses));
        let f = filter.read().clone();
        async move {
            let (op, boss) = key?;
            api::get_boss_pulls(&op, &boss, &f).await
        }
    });
    let pulls_read = pulls.read();
    let rows: &[PullRow] = pulls_read.as_ref().and_then(|p| p.as_deref()).unwrap_or(&[]);
    use_restore_scroll(
        &[OV_RAIL, OV_MAIN, OV_TABLE],
        !loading && (current_node.is_none() || pulls_read.is_some()),
    );

    // Header cards
    let kills = rows.iter().filter(|r| r.success).count();
    let best = rows
        .iter()
        .filter(|r| !r.success)
        .filter_map(|r| r.boss_hp_pct)
        .min_by(f32::total_cmp);
    // Cleared: fastest kill. Otherwise: furthest progress (lowest HP)
    let fastest_kill = rows.iter().filter(|r| r.success).map(|r| r.duration_seconds).min();
    let best_label = if let Some(secs) = fastest_kill {
        formatting::format_duration(secs)
    } else if let Some(pct) = best {
        format!("{} %", formatting::format_decimal(pct, 1, eu))
    } else {
        "-".into()
    };
    // Average time to kill: clears only; wipes would drag it toward the wipe point
    let avg_ttk = (kills > 0).then(|| {
        rows.iter()
            .filter(|r| r.success)
            .map(|r| r.duration_seconds)
            .sum::<i64>()
            / kills as i64
    });
    // Clears only, whatever the filter shows: a wipe's burst is not a parse
    let max_dps = rows.iter().filter(|r| r.success).filter_map(|r| r.dps).max();
    let by_discipline = super::disciplines::summarize(rows);

    let key = *sort_key.read();
    let picked = pick.read().clone();
    let mut visible: Vec<&PullRow> = rows
        .iter()
        .filter(|r| picked.as_ref().is_none_or(|p| p.matches(r)))
        .collect();
    visible.sort_by(|a, b| {
        let ord = match key {
            SortKey::Date => a.timestamp.cmp(&b.timestamp),
            SortKey::Duration => a.duration_seconds.cmp(&b.duration_seconds),
            SortKey::Dps => a.dps.cmp(&b.dps),
            SortKey::Hps => a.hps.cmp(&b.hps),
        };
        if *sort_desc.read() { ord.reverse() } else { ord }
    });
    // The table renders a page at a time; a new boss, filter, pick or sort starts over
    let page_key = format!(
        "{current:?}|{key:?}|{}|{}|{}",
        *sort_desc.read(),
        rows.len(),
        visible.len()
    );
    let paged = use_paged(&page_key);
    let shown = visible.len().min(paged.limit(&page_key));
    let total = visible.len();
    let scroll_key = page_key.clone();
    let mut on_sort = move |key: SortKey| {
        if *sort_key.read() == key {
            sort_desc.toggle();
        } else {
            sort_key.set(key);
            sort_desc.set(true);
        }
    };
    let sort_class = move |k: SortKey| {
        if *sort_key.read() != k {
            "sortable-header"
        } else if *sort_desc.read() {
            "sortable-header sorted desc"
        } else {
            "sortable-header sorted asc"
        }
    };
    let fmt_opt = move |n: Option<i64>| {
        n.map(|v| formatting::format_compact(v, eu))
            .unwrap_or_else(|| "-".into())
    };

    let collapsed = props.state.read().history.sidebar_collapsed;
    rsx! {
        div { class: "pull-history-body",
            aside { class: if collapsed { "explorer-sidebar collapsed" } else { "explorer-sidebar" },
                super::SidebarHeader { state: props.state, icon: "fa-solid fa-skull", title: "Bosses" }
                if !collapsed {
                    HistoryToolbar { filter, runs: false }
                    div { class: "sidebar-search",
                        input {
                            class: "search-input",
                            r#type: "text",
                            placeholder: "Filter bosses...",
                            value: "{boss_search}",
                            oninput: move |e| boss_search.set(e.value()),
                        }
                    }
                    div { id: OV_RAIL, class: "sidebar-encounter-list", onscroll: move |_| save_scroll(OV_RAIL),
                        if !loading && groups.is_empty() {
                            div { class: "sidebar-empty",
                                i { class: "fa-solid fa-clock-rotate-left" }
                                p { "No recorded pulls" }
                                p { class: "hint", "Widen the filters, or re-scan your logs from the Logs tab." }
                            }
                        }
                        for (g, tree) in groups.iter() {
                            super::ContentGroupHeader { group: *g, count: tree.iter().flat_map(|(_, n)| n).map(|n| n.pulls as usize).sum::<usize>(), closed: closed_groups }
                            // A search opens every group so hits are visible
                            if !search.is_empty() || !closed_groups.read().contains(g) {
                                div { class: "sidebar-group-body",
                                    for (op, nodes) in tree.iter() {
                                        {
                                            let op_key = op.to_string();
                                            let is_collapsed = search.is_empty() && !expanded.read().contains(*op);
                                            let chevron = if is_collapsed { "fa-chevron-right" } else { "fa-chevron-down" };
                                            let op_pulls: u32 = nodes.iter().map(|n| n.pulls).sum();
                                            rsx! {
                                                div {
                                                    class: "sidebar-section-header",
                                                    onclick: move |_| {
                                                        let mut set = expanded.write();
                                                        if !set.remove(&op_key) {
                                                            set.insert(op_key.clone());
                                                        }
                                                    },
                                                    i { class: "fa-solid {chevron} collapse-icon" }
                                                    span { class: "section-area", "{op}" }
                                                    span { class: "section-count", "{op_pulls}" }
                                                }
                                                if !is_collapsed {
                                                    for node in nodes.iter() {
                                                        {
                                                            let key = (node.operation.clone(), node.boss.clone());
                                                            let is_selected = current.as_ref() == Some(&key);
                                                            rsx! {
                                                                div {
                                                                    class: if is_selected { "sidebar-encounter-item selected" } else { "sidebar-encounter-item" },
                                                                    onclick: move |_| selected.set(Some(key.clone())),
                                                                    div { class: "encounter-main",
                                                                        span { class: "encounter-name", "{node.boss}" }
                                                                        span { class: "pull-tree-count", title: "pulls · kills", "{node.pulls} · {node.kills}" }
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
                        }
                    }
                }
            }

            section { id: OV_MAIN, class: "pull-history-main boss-stats", onscroll: move |_| save_scroll(OV_MAIN),
                if let Some(node) = current_node {
                    div { class: "pull-history-header",
                        div { class: "pull-history-title",
                            button {
                                class: "btn btn-xs btn-ghost",
                                title: "Back to every operation",
                                onclick: move |_| selected.set(None),
                                i { class: "fa-solid fa-arrow-left" }
                                " All Bosses"
                            }
                            h3 { "{node.boss}" }
                            span { class: "pull-history-operation", "{node.operation}" }
                            SubsetChips { filter }
                        }
                    }
                    div { class: "history-cards",
                        div { class: "history-card", div { class: "k", "Pulls" } div { class: "v", "{rows.len()}" } }
                        div { class: "history-card good", div { class: "k", "Kills" }
                            div { class: "v", "{kills} "
                                if !rows.is_empty() { span { class: "sub", "{kills * 100 / rows.len()} %" } }
                            }
                        }
                        div { class: "history-card", title: if fastest_kill.is_some() { "Fastest Kill" } else { "Furthest Progress" },
                            div { class: "k", "Best" }
                            // A kill time reads like the other values; only the longer progress text shrinks
                            div { class: if fastest_kill.is_some() { "v" } else { "v small" }, "{best_label}" }
                        }
                        div { class: "history-card", title: "Average time to kill across clears",
                            div { class: "k", "Avg TTK" }
                            div { class: "v", {avg_ttk.map(formatting::format_duration).unwrap_or_else(|| "—".into())} }
                        }
                        div { class: "history-card dmg", title: "Your highest DPS on a kill", div { class: "k", "Max DPS" } div { class: "v", {fmt_opt(max_dps)} } }
                    }
                    PullCharts { pulls, pick, kills_only: filter.read().kills_only }
                    super::challenge_bests::ChallengeBests { pulls, european: eu }
                    StatTabBar { tab: stat_tab }
                    if stat_tab() == StatTab::Disciplines {
                        super::disciplines::DisciplineTable { stats: by_discipline, filter, european: eu }
                    } else if stat_tab() == StatTab::Challenges {
                        super::challenge_table::ChallengeTable { pulls, european: eu }
                    } else if let Some(p) = picked.as_ref() {
                        div { class: "history-pick",
                            i { class: "fa-solid fa-filter" }
                            " Showing {p.label(rows)} · {visible.len()} of {rows.len()} pulls"
                            button { class: "btn btn-xs btn-ghost", title: "Show every pull again", onclick: move |_| pick.set(None), i { class: "fa-solid fa-xmark" } " Clear" }
                        }
                    }
                    if stat_tab() == StatTab::Pulls {
                    div { id: OV_TABLE, class: "pull-history-table-wrap", onscroll: move |_| paged.on_scroll(OV_TABLE, &scroll_key, total),
                        table { class: "pull-history-table",
                            thead {
                                tr {
                                    th { class: sort_class(SortKey::Date), onclick: move |_| on_sort(SortKey::Date), "Date" }
                                    th { "Result" }
                                    th { class: sort_class(SortKey::Duration), onclick: move |_| on_sort(SortKey::Duration), "Duration" }
                                    th { "Difficulty" }
                                    th { "Character" }
                                    th { "Discipline" }
                                    th { class: sort_class(SortKey::Dps), onclick: move |_| on_sort(SortKey::Dps), "DPS" }
                                    th { class: sort_class(SortKey::Hps), onclick: move |_| on_sort(SortKey::Hps), "HPS" }
                                    th { "Tags" }
                                    th { "" }
                                }
                            }
                            tbody {
                                for row in visible[..shown].iter() {
                                    {
                                        let (label, class) = result_badge(row, eu);
                                        rsx! {
                                            tr {
                                                key: "{row.filename}:{row.encounter_id}",
                                                class: match (row.path.is_some(), row.hidden) {
                                                    (true, true) => "run-row pull-hidden",
                                                    (true, false) => "run-row",
                                                    (false, true) => "pull-hidden",
                                                    (false, false) => "",
                                                },
                                                // The whole row opens the pull; the action cell keeps its own clicks
                                                onclick: {
                                                    let (path, encounter_id) = (row.path.clone(), row.encounter_id);
                                                    move |_| {
                                                        if let Some(path) = path.clone() && !opener.busy() {
                                                            opener.open(path, Some(encounter_id));
                                                        }
                                                    }
                                                },
                                                td { {short_ts(&row.timestamp)} }
                                                td {
                                                    span { class: "{class}", "{label}" }
                                                    if row.partial { span { class: "pull-partial", title: "Log ended before combat did", " ⚠" } }
                                                }
                                                td { class: "num", {formatting::format_duration(row.duration_seconds)} }
                                                td {
                                                    {
                                                        let (tier, size) = difficulty_parts(&row.difficulty);
                                                        rsx! { span { class: "{tier_class(tier)}", {tier_label(tier, size, &row.difficulty)} } }
                                                    }
                                                }
                                                td {
                                                    PlayerName { name: row.character.clone(), rating: row.item_rating }
                                                }
                                                td {
                                                    span { class: "pull-discipline",
                                                        if let Some(icon) = row.role_icon.as_deref().and_then(get_role_icon) {
                                                            img { class: "role-icon", src: *icon, alt: "" }
                                                        }
                                                        if let Some(icon) = row.discipline_icon.as_deref().and_then(get_class_icon) {
                                                            img { class: "discipline-icon", src: *icon, alt: "" }
                                                        }
                                                        {row.discipline.clone().unwrap_or_else(|| "-".into())}
                                                    }
                                                }
                                                td { class: "num", {fmt_opt(row.dps)} }
                                                td { class: "num", {fmt_opt(row.hps)} }
                                                td {
                                                    for t in row.tags.iter() {
                                                        span { class: "run-tag small", "{t}" }
                                                    }
                                                }
                                                // Parsely, open / restore, hide: one action cell
                                                td { class: "pull-row-actions", onclick: move |e| e.stop_propagation(),
                                                    if let Some(link) = row.parsely.clone() {
                                                        button {
                                                            class: "btn btn-xs btn-ghost",
                                                            title: "View on Parsely",
                                                            onclick: move |_| {
                                                                let link = link.clone();
                                                                spawn(async move { api::open_url(&link).await });
                                                            },
                                                            i { class: "fa-solid fa-up-right-from-square" }
                                                        }
                                                    }
                                                    if row.path.is_some() {
                                                        button {
                                                            class: "btn btn-xs btn-ghost",
                                                            title: "Compare this pull with another",
                                                            onclick: {
                                                                let (filename, start_ms) = (row.filename.clone(), row.start_ms);
                                                                move |_| compare.open_pull(filename.clone(), start_ms)
                                                            },
                                                            i { class: "fa-solid fa-code-compare" }
                                                        }
                                                    }
                                                    if let Some(path) = row.path.clone() {
                                                        button {
                                                            class: "btn btn-xs btn-ghost",
                                                            title: "Open this pull in Encounter Analysis",
                                                            disabled: opener.busy(),
                                                            onclick: {
                                                                let encounter_id = row.encounter_id;
                                                                move |_| opener.open(path.clone(), Some(encounter_id))
                                                            },
                                                            i { class: "fa-solid fa-magnifying-glass-chart" }
                                                        }
                                                    } else if row.archived {
                                                        button {
                                                            class: "btn btn-xs btn-ghost",
                                                            title: "The log is archived: restore it, then open this pull in Encounter Analysis",
                                                            disabled: opener.busy(),
                                                            onclick: {
                                                                let (filename, encounter_id) = (row.filename.clone(), row.encounter_id);
                                                                move |_| opener.restore_and_open(filename.clone(), Some(encounter_id))
                                                            },
                                                            i { class: "fa-solid fa-box-open" }
                                                        }
                                                    } else {
                                                        span { class: "pull-log-missing", title: "Log file no longer exists", i { class: "fa-solid fa-file-circle-xmark" } }
                                                    }
                                                    {
                                                        let (filename, start_ms, hidden) = (row.filename.clone(), row.start_ms, row.hidden);
                                                        rsx! {
                                                            button {
                                                                class: "btn btn-xs btn-ghost",
                                                                title: if hidden { "Show this pull in the statistics again" } else { "Hide this pull (practice, bugged fight) from the statistics" },
                                                                onclick: move |_| {
                                                                    let filename = filename.clone();
                                                                    spawn(async move {
                                                                        if api::set_pull_hidden(&filename, start_ms, !hidden).await.is_ok() {
                                                                            pulls.restart();
                                                                            overview.restart();
                                                                        }
                                                                    });
                                                                },
                                                                i { class: if hidden { "fa-solid fa-eye" } else { "fa-solid fa-eye-slash" } }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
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
                } else if !loading {
                    super::boss_splash::BossSplash { bosses: bosses.to_vec(), selected, expanded, filter }
                }
            }
        }
    }
}
