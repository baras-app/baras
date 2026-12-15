//! Fields of the Compare pop-up's two header lines: the line that identifies
//! a pull, the field each side's pull is picked in, and the player field.

use std::collections::HashMap;

use dioxus::prelude::*;

use baras_types::formatting::format_duration;
use baras_types::history::PullRow;
use baras_types::{CompareCandidates, CompareFilter, ComparePull, RaidOverviewRow};

use super::Shared;
use super::numbers::player_cell;
use super::pick_list::PickList;
use crate::components::PlayerName;
use crate::components::class_icons::get_class_icon;
use crate::components::history::{day_label, day_of};

fn result(r: &PullRow) -> String {
    match (r.success, r.boss_hp_pct) {
        (true, _) => "Kill".to_string(),
        (false, Some(hp)) => format!("Wipe at {hp:.0}%"),
        (false, None) => "Wipe".to_string(),
    }
}

/// "Fri Dec 11" for an ISO time; the year when it is not this one
pub(super) fn day(ts: &str) -> String {
    day_of(ts).map(day_label).unwrap_or_default()
}

/// Who logged it, result, length, which pull of its night, and the day with
/// the run's tags: the same on every row
#[component]
pub(super) fn PullLine(pull: ComparePull) -> Element {
    let row = &pull.row;
    let icon = row.discipline_icon.as_deref().and_then(get_class_icon);
    let place = if pull.run.is_some() {
        "Pulls of this boss that night"
    } else {
        "Pulls of this boss in the same log"
    };
    let when = std::iter::once(day(&row.timestamp))
        .chain(row.tags.iter().cloned())
        .collect::<Vec<_>>()
        .join(" · ");
    rsx! {
        span { class: "compare-pull-line",
            span { class: "compare-named",
                if let Some(asset) = icon {
                    img {
                        class: "class-icon",
                        src: *asset,
                        title: "{row.discipline.as_deref().unwrap_or(\"\")}",
                        alt: "",
                    }
                }
                span { class: "compare-name", title: "Logged by {row.character}",
                    PlayerName { name: row.character.clone(), rating: row.item_rating }
                }
            }
            span { class: if row.success { "compare-kill" }, "{result(row)}" }
            span { class: "compare-pull-length", "{format_duration(row.duration_seconds)}" }
            span { title: place, "Pull {pull.number} of {pull.of}" }
            span { class: "compare-name", title: "{when}", "{when}" }
        }
    }
}

/// One side's pull: the pull shown, opening the list it is picked from
#[component]
pub(super) fn PullPicker(
    current: ComparePull,
    candidates: Shared<CompareCandidates>,
    /// The other side's pull: listed, never pickable
    other: ComparePull,
    /// List the opened character's own bests
    show_mine: bool,
    filter: Signal<CompareFilter>,
    on_pick: EventHandler<ComparePull>,
) -> Element {
    let mut open = use_signal(|| false);
    rsx! {
        div { class: "nav-menu compare-pick",
            button {
                class: "compare-pick-btn",
                title: "Pull to compare",
                onclick: move |_| open.toggle(),
                PullLine { pull: current.clone() }
                i { class: "fa-solid fa-chevron-down" }
            }
            if open() {
                div { class: "nav-menu-backdrop", onclick: move |_| open.set(false) }
                PickList {
                    current,
                    candidates,
                    other,
                    show_mine,
                    filter,
                    on_pick: move |p| {
                        open.set(false);
                        on_pick.call(p);
                    },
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
    /// Item ratings logged on the pull
    ratings: HashMap<String, u16>,
    on_pick: EventHandler<Option<String>>,
) -> Element {
    let mut open = use_signal(|| false);
    let players: Vec<RaidOverviewRow> = players.into_iter().filter(|r| r.entity_type == "Player").collect();
    let shown = players.iter().find(|r| Some(&r.name) == current.as_ref()).cloned();
    let rating_of = |r: Option<&RaidOverviewRow>| ratings.get(&r?.name).copied();
    let whole_raid = rsx! {
        span { class: "compare-named",
            i { class: "fa-solid fa-users" }
            span { class: "compare-name", "Whole Raid" }
        }
    };
    rsx! {
        div { class: "nav-menu compare-pick compare-pick-player",
            button {
                class: "compare-pick-btn",
                title: "Compare the whole raid or one player",
                onclick: move |_| open.toggle(),
                if shown.is_some() {
                    {player_cell(shown.as_ref(), (rating_of(shown.as_ref()), None))}
                } else {
                    {whole_raid.clone()}
                }
                i { class: "fa-solid fa-chevron-down" }
            }
            if open() {
                div { class: "nav-menu-backdrop", onclick: move |_| open.set(false) }
                div { class: "nav-menu-list compare-pick-list",
                    div { class: "compare-pick-body",
                        button {
                            class: if current.is_none() { "nav-menu-item active" } else { "nav-menu-item" },
                            onclick: move |_| {
                                open.set(false);
                                on_pick.call(None);
                            },
                            {whole_raid}
                        }
                        for r in players {
                            button {
                                key: "{r.name}",
                                class: if Some(&r.name) == current.as_ref() { "nav-menu-item active" } else { "nav-menu-item" },
                                onclick: {
                                    let name = r.name.clone();
                                    move |_| {
                                        open.set(false);
                                        on_pick.call(Some(name.clone()));
                                    }
                                },
                                {player_cell(Some(&r), (rating_of(Some(&r)), None))}
                            }
                        }
                    }
                }
            }
        }
    }
}
