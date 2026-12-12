//! Fields of the Compare pop-up's two header lines: the line that identifies
//! a pull, the list the second pull is picked from, and the player field.

use dioxus::prelude::*;

use baras_types::formatting::format_duration;
use baras_types::history::PullRow;
use baras_types::{ComparePull, RaidOverviewRow};

use super::numbers::player_cell;
use crate::components::class_icons::get_class_icon;
use crate::components::history::short_ts;

fn result(r: &PullRow) -> String {
    match (r.success, r.boss_hp_pct) {
        (true, _) => "Kill".to_string(),
        (false, Some(hp)) => format!("Wipe at {hp:.0}%"),
        (false, None) => "Wipe".to_string(),
    }
}

/// Result, length, which pull of its session, when, and who logged it
#[component]
pub(super) fn PullLine(pull: ComparePull) -> Element {
    let row = &pull.row;
    let icon = row.discipline_icon.as_deref().and_then(get_class_icon);
    rsx! {
        span { class: "compare-pull-line",
            span { class: if row.success { "compare-kill" }, "{result(row)}" }
            span { class: "compare-pull-length", "{format_duration(row.duration_seconds)}" }
            span { title: "Pulls of this boss in the same log", "Pull {pull.number} of {pull.of}" }
            span { "{short_ts(&row.timestamp)}" }
            span { class: "compare-named",
                if let Some(asset) = icon {
                    img {
                        class: "class-icon",
                        src: *asset,
                        title: "{row.discipline.as_deref().unwrap_or(\"\")}",
                        alt: "",
                    }
                }
                span { class: "compare-name", title: "Logged by {row.character}", "{row.character}" }
            }
        }
    }
}

#[component]
pub(super) fn PullPicker(
    current: ComparePull,
    others: Vec<ComparePull>,
    on_pick: EventHandler<ComparePull>,
) -> Element {
    let mut open = use_signal(|| false);
    let key = |p: &ComparePull| (p.row.filename.clone(), p.row.start_ms);
    let current_key = key(&current);
    rsx! {
        div { class: "compare-pick",
            button {
                class: "compare-pick-btn",
                title: "Pull to compare with",
                onclick: move |_| open.toggle(),
                PullLine { pull: current }
                i { class: "fa-solid fa-chevron-down" }
            }
            if open() {
                div { class: "compare-pick-backdrop", onclick: move |_| open.set(false) }
                div { class: "compare-pick-list",
                    for p in others {
                        button {
                            key: "{p.row.filename}|{p.row.start_ms}",
                            class: if key(&p) == current_key { "compare-pick-row active" } else { "compare-pick-row" },
                            onclick: {
                                let p = p.clone();
                                move |_| {
                                    open.set(false);
                                    on_pick.call(p.clone());
                                }
                            },
                            PullLine { pull: p.clone() }
                        }
                    }
                }
            }
        }
    }
}

/// Who of a pull is compared: the whole raid, or one of its players
#[component]
pub(super) fn PlayerPicker(
    current: Option<String>,
    players: Vec<RaidOverviewRow>,
    on_pick: EventHandler<Option<String>>,
) -> Element {
    let mut open = use_signal(|| false);
    let players: Vec<RaidOverviewRow> = players.into_iter().filter(|r| r.entity_type == "Player").collect();
    let shown = players.iter().find(|r| Some(&r.name) == current.as_ref()).cloned();
    let whole_raid = rsx! {
        span { class: "compare-named",
            i { class: "fa-solid fa-users" }
            span { class: "compare-name", "Whole Raid" }
        }
    };
    rsx! {
        div { class: "compare-pick compare-pick-player",
            button {
                class: "compare-pick-btn",
                title: "Compare the whole raid or one player",
                onclick: move |_| open.toggle(),
                if shown.is_some() {
                    {player_cell(shown.as_ref())}
                } else {
                    {whole_raid.clone()}
                }
                i { class: "fa-solid fa-chevron-down" }
            }
            if open() {
                div { class: "compare-pick-backdrop", onclick: move |_| open.set(false) }
                div { class: "compare-pick-list",
                    button {
                        class: if current.is_none() { "compare-pick-row active" } else { "compare-pick-row" },
                        onclick: move |_| {
                            open.set(false);
                            on_pick.call(None);
                        },
                        {whole_raid}
                    }
                    for r in players {
                        button {
                            key: "{r.name}",
                            class: if Some(&r.name) == current.as_ref() { "compare-pick-row active" } else { "compare-pick-row" },
                            onclick: {
                                let name = r.name.clone();
                                move |_| {
                                    open.set(false);
                                    on_pick.call(Some(name.clone()));
                                }
                            },
                            {player_cell(Some(&r))}
                        }
                    }
                }
            }
        }
    }
}
