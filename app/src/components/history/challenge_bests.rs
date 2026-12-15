//! Personal challenge bests for the selected boss: the owner's best total and,
//! on per-occurrence challenges, best single window, within the page's
//! filters. A line opens its pull.

use dioxus::prelude::*;

use baras_types::formatting;
use baras_types::history::{PullRow, difficulty_parts};

use crate::components::PlayerName;
use crate::components::class_icons::get_class_icon;
use crate::components::file_open::FileOpener;
use crate::components::use_file_opener;

/// One best: its value and the pull
pub(super) struct Best<'a> {
    pub value: i64,
    pub per_second: Option<f32>,
    pub row: &'a PullRow,
}

/// A challenge value as shown: per second for amounts, raw for counts
pub(super) fn shown(value: i64, per_second: Option<f32>, european: bool) -> String {
    match per_second {
        Some(ps) => format!("{}/s", formatting::format_compact(ps as i64, european)),
        None => formatting::format_compact(value, european),
    }
}

/// The owner's best total and best single window of one challenge in `rows`
pub(super) fn bests<'a>(rows: &[&'a PullRow], name: &str) -> (Option<Best<'a>>, Option<Best<'a>>) {
    let of = |r: &&'a PullRow| r.challenges.iter().find(|c| c.name == name).map(|c| (c, *r));
    let total = pick(rows.iter().filter_map(of).map(|(c, row)| Best {
        value: c.value,
        per_second: c.per_second,
        row,
    }));
    let single = pick(rows.iter().filter_map(of).filter_map(|(c, row)| {
        c.best_single.as_ref().map(|s| Best {
            value: s.value,
            per_second: s.per_second,
            row,
        })
    }));
    (total, single)
}

/// Challenge names in first-seen order
pub(super) fn challenge_names<'a>(rows: &[&'a PullRow]) -> Vec<&'a str> {
    let mut names: Vec<&str> = Vec::new();
    for c in rows.iter().flat_map(|r| &r.challenges) {
        if !names.contains(&c.name.as_str()) {
            names.push(&c.name);
        }
    }
    names
}

/// Higher per-second wins when the challenge has rates, else higher value;
/// the earliest pull wins a tie (the record stood from then)
fn pick<'a>(candidates: impl Iterator<Item = Best<'a>>) -> Option<Best<'a>> {
    candidates.reduce(|best, b| {
        let key = |x: &Best| (x.per_second.unwrap_or(0.0), x.value);
        let (kb, kbest) = (key(&b), key(&best));
        if kb > kbest || (kb == kbest && b.row.timestamp < best.row.timestamp) {
            b
        } else {
            best
        }
    })
}

/// Difficulty (tier, group size); bests only compare like with like
type Difficulty = (&'static str, u8);

fn difficulty_of(r: &PullRow) -> Difficulty {
    difficulty_parts(&r.difficulty)
}

/// "SM 8", "VM 8", "MM 16"
fn short_label((tier, size): Difficulty) -> String {
    let t = match tier {
        "Master" => "MM",
        "Veteran" => "VM",
        "Story" => "SM",
        other => other,
    };
    match size {
        0 => t.to_string(),
        n => format!("{t} {n}"),
    }
}

/// Story < Veteran < Master, then 8 < 16
fn rank((tier, size): Difficulty) -> (u8, u8) {
    let t = match tier {
        "Master" => 3,
        "Veteran" => 2,
        "Story" => 1,
        _ => 0,
    };
    (t, size)
}

#[component]
pub(super) fn ChallengeBests(pulls: Resource<Option<Vec<PullRow>>>, european: bool) -> Element {
    let opener = use_file_opener();
    let mut picked = use_signal(|| None::<Difficulty>);
    let read = pulls.read();
    let rows: Vec<&PullRow> = read
        .as_ref()
        .and_then(|p| p.as_deref())
        .unwrap_or(&[])
        .iter()
        .filter(|r| !r.hidden && !r.challenges.is_empty())
        .collect();
    let mut tiers: Vec<Difficulty> = rows.iter().map(|r| difficulty_of(r)).collect();
    tiers.sort_by_key(|d| rank(*d));
    tiers.dedup();
    // Starts on the highest 8-man difficulty (else the highest); a pick no
    // longer present (filters changed) falls back the same way
    let default = tiers.iter().rev().find(|t| t.1 == 8).or(tiers.last()).copied();
    let tier = picked().filter(|t| tiers.contains(t)).or(default);
    let rows: Vec<&PullRow> = match tier {
        Some(t) => rows.into_iter().filter(|r| difficulty_of(r) == t).collect(),
        None => rows,
    };
    let names: Vec<String> = challenge_names(&rows).into_iter().map(String::from).collect();
    if names.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "challenge-bests",
            // One difficulty for every card, so they compare like with like
            if tiers.len() > 1 {
                div { class: "filter-pills challenge-bests-tiers",
                    for t in tiers.iter().rev().copied() {
                        button {
                            key: "{t.0}{t.1}",
                            class: if tier == Some(t) { "seg active" } else { "seg" },
                            onclick: move |_| picked.set(Some(t)),
                            {short_label(t)}
                        }
                    }
                }
            } else if let Some(t) = tier {
                span { class: "challenge-bests-tier", {short_label(t)} }
            }
            for name in names.iter() {
                {best_card(&rows, name, opener, european)}
            }
        }
    }
}

/// One challenge's best total and best single window on `rows`
fn best_card(rows: &[&PullRow], name: &str, opener: FileOpener, european: bool) -> Element {
    let (total, single) = bests(rows, name);

    // One block per best: label, the value large, then who and when
    let stat = |label: &'static str, b: Best| {
        let shown = shown(b.value, b.per_second, european);
        let icon = b.row.discipline_icon.as_deref().and_then(get_class_icon);
        let discipline = b.row.discipline.clone().unwrap_or_default();
        let path = b.row.path.clone();
        let eid = b.row.encounter_id;
        rsx! {
            div {
                class: if path.is_some() { "challenge-best-stat challenge-best-open" } else { "challenge-best-stat" },
                title: if path.is_some() { "Click to open this pull" } else { "" },
                onclick: move |_| {
                    if let Some(path) = path.clone() && !opener.busy() {
                        opener.open(path, Some(eid));
                    }
                },
                div { class: "challenge-best-label", "{label}" }
                div { class: "challenge-best-value", "{shown}" }
                div { class: "challenge-best-who",
                    if let Some(icon) = icon {
                        img { class: "discipline-icon", src: *icon, title: "{discipline}", alt: "" }
                    }
                    span { class: "challenge-best-char",
                        PlayerName { name: b.row.character.clone(), rating: b.row.item_rating }
                    }
                    span { class: "challenge-best-date", {crate::display::date_short(&b.row.timestamp)} }
                }
            }
        }
    };

    rsx! {
        div { key: "{name}", class: "challenge-best",
            div { class: "challenge-best-name", "{name}" }
            div { class: "challenge-best-stats",
                if let Some(b) = total {
                    {stat("Best Total", b)}
                }
                if let Some(b) = single {
                    {stat("Best Single", b)}
                }
            }
        }
    }
}
