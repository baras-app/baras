//! The list a side's pull is picked from: filters, the one-click baselines,
//! then every pull, newest first, one row each

use dioxus::prelude::*;

use baras_types::{Baseline, CompareCandidates, CompareFilter, ComparePull, baselines, pool};

use super::Shared;
use super::picker::PullLine;
use crate::components::multi_select::{MultiSelect, plain_entries};
use crate::components::toggle_switch::ToggleSwitch;

fn key(p: &ComparePull) -> (String, i64) {
    (p.row.filename.clone(), p.row.start_ms)
}

fn icon(b: &Baseline) -> &'static str {
    match b {
        Baseline::Previous => "fa-backward-step",
        _ => "fa-star",
    }
}

/// One pickable pull, with a baseline's label after it
fn pick_row(
    p: ComparePull,
    baseline: Option<Baseline>,
    current: &(String, i64),
    other: &(String, i64),
    on_pick: EventHandler<ComparePull>,
) -> Element {
    let k = key(&p);
    let taken = &k == other;
    let class = if &k == current {
        "nav-menu-item active"
    } else {
        "nav-menu-item"
    };
    let row_key = match &baseline {
        Some(b) => b.label(),
        None => format!("{}|{}", k.0, k.1),
    };
    rsx! {
        button {
            key: "{row_key}",
            class,
            disabled: taken,
            title: if taken { "On the other side" },
            onclick: {
                let p = p.clone();
                move |_| {
                    if !taken {
                        on_pick.call(p.clone());
                    }
                }
            },
            PullLine { pull: p.clone() }
            if let Some(b) = &baseline {
                span { class: "compare-pick-tag",
                    i { class: "fa-solid {icon(b)}" }
                    span { class: "compare-name", title: "{b.about()}", "{b.label()}" }
                }
            }
        }
    }
}

#[component]
pub(super) fn PickList(
    current: ComparePull,
    candidates: Shared<CompareCandidates>,
    other: ComparePull,
    show_mine: bool,
    filter: Signal<CompareFilter>,
    on_pick: EventHandler<ComparePull>,
) -> Element {
    let f = filter();
    let all = pool(&candidates);
    let distinct = |of: fn(&ComparePull) -> Vec<String>| {
        let mut v: Vec<String> = all.iter().flat_map(of).collect();
        v.sort();
        v.dedup();
        v
    };
    let tags = distinct(|p| p.row.tags.clone());
    let characters = distinct(|p| vec![p.row.character.clone()]);
    let mut patches = distinct(|p| vec![p.row.game_version.clone()]);
    patches.retain(|v| !v.is_empty());
    let picks = baselines(&candidates, &f, &other, show_mine);
    let shown: Vec<ComparePull> = all.iter().filter(|p| f.keeps(p)).cloned().collect();
    let divided = !picks.is_empty() && !shown.is_empty();
    let (cur, oth) = (key(&current), key(&other));

    rsx! {
        div { class: "nav-menu-list compare-pick-list",
            div { class: "compare-pick-filters",
                if !tags.is_empty() {
                    MultiSelect {
                        any_label: "All Tags",
                        noun: "tags",
                        entries: plain_entries(&tags),
                        picked: f.tags.clone(),
                        on_change: move |picked| filter.write().tags = picked,
                    }
                }
                if characters.len() > 1 {
                    MultiSelect {
                        any_label: "All Characters",
                        noun: "characters",
                        entries: plain_entries(&characters),
                        picked: f.characters.clone(),
                        on_change: move |picked| filter.write().characters = picked,
                    }
                }
                if patches.len() > 1 {
                    MultiSelect {
                        any_label: "All Patches",
                        noun: "patches",
                        entries: plain_entries(&patches),
                        picked: f.patches.clone(),
                        on_change: move |picked| filter.write().patches = picked,
                    }
                }
                ToggleSwitch {
                    label: "Kills Only",
                    checked: f.kills_only,
                    on_change: move |checked: bool| filter.write().kills_only = checked,
                }
            }
            div { class: "compare-pick-body",
                for (b, p) in picks {
                    {pick_row(p, Some(b), &cur, &oth, on_pick)}
                }
                if divided {
                    div { class: "nav-menu-divider" }
                }
                for p in shown.iter().cloned() {
                    {pick_row(p, None, &cur, &oth, on_pick)}
                }
                if shown.is_empty() {
                    div { class: "compare-pick-empty text-muted", "No Matching Pulls" }
                }
            }
        }
    }
}
