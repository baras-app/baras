//! The owner's challenge numbers per discipline: a header row per discipline
//! with Total and (per-occurrence) Individual column groups per challenge,
//! each Best | Avg. A header expands to that discipline's pulls, each value in
//! its group's Best column; a pull row opens the pull.

use dioxus::prelude::*;

use std::collections::HashSet;

use baras_types::history::PullRow;

use super::challenge_bests::{bests, challenge_names, shown};
use super::overview::{result_badge, short_ts};
use crate::components::PlayerName;
use crate::components::class_icons::{get_class_icon, get_role_icon};
use crate::components::use_file_opener;

/// Mean of the owner's values (per second when the challenge has rates) on
/// the pulls that have one; the single is the mean of each pull's best window
fn averages(rows: &[&PullRow], name: &str) -> (Option<(i64, Option<f32>)>, Option<(i64, Option<f32>)>) {
    let mean = |vals: Vec<(i64, Option<f32>)>| {
        let n = vals.len();
        (n > 0).then(|| {
            let value = vals.iter().map(|v| v.0).sum::<i64>() / n as i64;
            let rates: Vec<f32> = vals.iter().filter_map(|v| v.1).collect();
            let rate = (rates.len() == n).then(|| rates.iter().sum::<f32>() / n as f32);
            (value, rate)
        })
    };
    let lines: Vec<_> = rows
        .iter()
        .filter_map(|r| r.challenges.iter().find(|c| c.name == name))
        .collect();
    (
        mean(lines.iter().map(|c| (c.value, c.per_second)).collect()),
        mean(
            lines
                .iter()
                .filter_map(|c| c.best_single.as_ref().map(|s| (s.value, s.per_second)))
                .collect(),
        ),
    )
}

#[component]
pub(super) fn ChallengeTable(pulls: Resource<Option<Vec<PullRow>>>, european: bool) -> Element {
    let opener = use_file_opener();
    let mut open = use_signal(HashSet::<String>::new);
    let read = pulls.read();
    let rows: Vec<&PullRow> = read
        .as_ref()
        .and_then(|p| p.as_deref())
        .unwrap_or(&[])
        .iter()
        .filter(|r| !r.hidden)
        .collect();
    let names = challenge_names(&rows);
    if names.is_empty() {
        return rsx! {
            div { class: "panel-placeholder", p { "No challenge values on these pulls." } }
        };
    }
    // Disciplines, most played first, each with its pulls that have a value
    let mut groups: Vec<(&PullRow, Vec<&PullRow>)> = Vec::new();
    for r in rows
        .iter()
        .filter(|r| r.discipline.is_some() && !r.challenges.is_empty())
    {
        match groups.iter_mut().find(|(first, _)| first.discipline == r.discipline) {
            Some((_, g)) => g.push(r),
            None => groups.push((r, vec![r])),
        }
    }
    groups.sort_by_key(|(_, g)| std::cmp::Reverse(g.len()));
    // Column groups: each challenge's total, then its single windows when
    // it tracks them
    let columns: Vec<(&str, bool)> = names
        .iter()
        .flat_map(|n| {
            let single = rows
                .iter()
                .any(|r| r.challenges.iter().any(|c| c.name == *n && c.best_single.is_some()));
            std::iter::once((*n, false)).chain(single.then_some((*n, true)))
        })
        .collect();
    let dash = || "—".to_string();

    rsx! {
        div { class: "pull-history-table-wrap challenge-table",
            table { class: "pull-history-table",
                thead {
                    tr {
                        th { rowspan: "2", colspan: "3", "Discipline" }
                        for (name, single) in columns.iter() {
                            th { key: "{name}-{single}", colspan: "2", class: "challenge-group",
                                if *single { "{name} Individual" } else { "{name} Total" }
                            }
                        }
                    }
                    tr {
                        for (name, single) in columns.iter() {
                            th { key: "{name}-{single}", class: "challenge-group", title: "Your best", "Best" }
                            th { title: "Your average over these pulls", "Avg" }
                        }
                    }
                }
                for (first, group) in groups.iter() {
                    {
                        let discipline = first.discipline.clone().unwrap_or_default();
                        let expanded = open.read().contains(&discipline);
                        let mut pulls_newest: Vec<&PullRow> = group.clone();
                        pulls_newest.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
                        rsx! {
                            tbody { key: "{discipline}",
                                tr { class: "run-row challenge-discipline-row",
                                    title: if expanded { "Hide this discipline's pulls" } else { "Show this discipline's pulls" },
                                    onclick: {
                                        let d = discipline.clone();
                                        move |_| {
                                            let mut set = open.write();
                                            if !set.remove(&d) {
                                                set.insert(d.clone());
                                            }
                                        }
                                    },
                                    td { colspan: "3",
                                        span { class: "pull-discipline",
                                            i { class: if expanded { "fa-solid fa-chevron-down challenge-caret" } else { "fa-solid fa-chevron-right challenge-caret" } }
                                            if let Some(icon) = first.role_icon.as_deref().and_then(get_role_icon) {
                                                img { class: "role-icon", src: *icon, alt: "" }
                                            }
                                            if let Some(icon) = first.discipline_icon.as_deref().and_then(get_class_icon) {
                                                img { class: "discipline-icon", src: *icon, alt: "" }
                                            }
                                            "{discipline}"
                                            span { class: "text-muted", " ({group.len()})" }
                                        }
                                    }
                                    for (name, single) in columns.iter().copied() {
                                        {
                                            let (best, best_single) = bests(group, name);
                                            let (avg, avg_single) = averages(group, name);
                                            let (best, avg) = if single {
                                                (
                                                    best_single.map(|b| shown(b.value, b.per_second, european)),
                                                    avg_single.map(|(v, ps)| shown(v, ps, european)),
                                                )
                                            } else {
                                                (
                                                    best.map(|b| shown(b.value, b.per_second, european)),
                                                    avg.map(|(v, ps)| shown(v, ps, european)),
                                                )
                                            };
                                            rsx! {
                                                td { key: "{name}-{single}", class: "challenge-group", {best.unwrap_or_else(dash)} }
                                                td { class: "num", {avg.unwrap_or_else(dash)} }
                                            }
                                        }
                                    }
                                }
                                if expanded {
                                    for r in pulls_newest.iter() {
                                        {
                                            let (badge, badge_class) = result_badge(r, european);
                                            let path = r.path.clone();
                                            let eid = r.encounter_id;
                                            rsx! {
                                                tr {
                                                    key: "{r.filename}-{r.start_ms}",
                                                    class: if path.is_some() { "challenge-pull-row run-row" } else { "challenge-pull-row" },
                                                    title: if path.is_some() { "Open this pull" } else { "" },
                                                    onclick: move |_| {
                                                        if let Some(path) = path.clone() && !opener.busy() {
                                                            opener.open(path, Some(eid));
                                                        }
                                                    },
                                                    td { class: "challenge-pull-date", {short_ts(&r.timestamp)} }
                                                    td { span { class: "{badge_class}", "{badge}" } }
                                                    td {
                                                        PlayerName { name: r.character.clone(), rating: r.item_rating }
                                                    }
                                                    for (name, single) in columns.iter().copied() {
                                                        {
                                                            let c = r.challenges.iter().find(|c| c.name == name);
                                                            let value = match (c, single) {
                                                                (Some(c), false) => Some(shown(c.value, c.per_second, european)),
                                                                (Some(c), true) => c.best_single.as_ref().map(|b| shown(b.value, b.per_second, european)),
                                                                (None, _) => None,
                                                            };
                                                            rsx! {
                                                                td { key: "{name}-{single}", class: "challenge-group", {value.unwrap_or_else(dash)} }
                                                                td {}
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
}
