//! Deaths inside the compared windows, both pulls in one list by time into
//! each window: who died first, and to what

use dioxus::prelude::*;

use baras_types::formatting::format_duration_f32;
use baras_types::{PlayerDeath, RaidOverviewRow};

use super::numbers::player_cell;
use super::{Card, Shown};
use crate::components::PlayerName;

/// A side's deaths inside its window: seconds into the window, the death and
/// its player's row and item rating
fn in_window(s: &Shown) -> Vec<(f32, &PlayerDeath, Option<&RaidOverviewRow>, Option<u16>)> {
    let Some(w) = s.data.window else { return Vec::new() };
    s.data
        .deaths
        .iter()
        .filter(|d| (w.start..=w.end).contains(&d.death_time_secs))
        .map(|d| {
            (
                d.death_time_secs - w.start,
                d,
                s.data.players.iter().find(|r| r.name == d.name),
                s.data.item_ratings.get(&d.name).copied(),
            )
        })
        .collect()
}

/// One row per death of either pull, earliest first; nothing when neither has one
#[component]
pub(super) fn Deaths(a: Shown, b: Shown, labels: (String, String)) -> Element {
    let mut rows: Vec<_> = [(&a, &labels.0), (&b, &labels.1)]
        .into_iter()
        .flat_map(|(s, label)| {
            in_window(s)
                .into_iter()
                .map(move |(at, d, row, rating)| (at, s.letter, label, d, row, rating))
        })
        .collect();
    if rows.is_empty() {
        return rsx! {};
    }
    rows.sort_by(|x, y| x.0.total_cmp(&y.0));
    rsx! {
        Card { title: "Deaths",
            div { class: "pull-history-table-wrap",
                table { class: "pull-history-table compare-table",
                    thead {
                        tr {
                            th { "Pull" }
                            th { class: "compare-num", title: "Time into the compared part of each pull", "Time" }
                            th { "Player" }
                            th { "Killed By" }
                        }
                    }
                    tbody {
                        for (i, (at, letter, label, d, row, rating)) in rows.into_iter().enumerate() {
                            tr { key: "{i}",
                                td { class: "compare-{letter}",
                                    span { class: "compare-named",
                                        span { class: "compare-swatch" }
                                        span { class: "compare-name", "{label}" }
                                    }
                                }
                                td { class: "num", "{format_duration_f32(at)}" }
                                td {
                                    if row.is_some() {
                                        {player_cell(row, (rating, None))}
                                    } else {
                                        PlayerName { name: d.name.clone(), rating }
                                    }
                                }
                                td {
                                    class: if d.killed_by.is_none() { "text-muted" },
                                    title: if d.killed_by.is_none() { "No hit on them was logged before the death" },
                                    "{d.killed_by.as_deref().unwrap_or(\"Unknown\")}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
