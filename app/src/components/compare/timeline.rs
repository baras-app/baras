//! Cooldowns timeline of the Compare pop-up: boss casts, then one row per
//! paired player with their cooldown presses.

use dioxus::prelude::*;

use baras_types::formatting::format_duration_f32;
use baras_types::{CastMark, CastRow, CompareSideData, pair_players};

use super::Shown;
use super::metric::Metric;
use super::navigator::tick_style;
use super::numbers::{logger_mark, player_cell_with, rating_of};
use crate::components::ability_icon::AbilityIcon;
use crate::components::mirror_names::{display_id, display_name};

const ICON_PX: u32 = 18;

/// Where a side's window starts and how long it is
fn window_of(d: &CompareSideData) -> (f32, f32) {
    d.window.map_or((0.0, 0.0), |w| (w.start, w.end - w.start))
}

/// Seconds between axis ticks for a span
fn tick_step(span: f32) -> f32 {
    match span {
        s if s <= 90.0 => 10.0,
        s if s <= 300.0 => 30.0,
        _ => 60.0,
    }
}

/// The time axis above the rows
fn axis(span: f32) -> Element {
    let step = tick_step(span);
    let ticks = (span / step).floor() as u32;
    rsx! {
        div { class: "compare-tl-row",
            div { class: "compare-tl-label" }
            div { class: "compare-tl-tracks compare-axis",
                for i in 0..=ticks {
                    span { key: "{i}", style: tick_style(i as f32 * step / span * 100.0), {format_duration_f32(i as f32 * step)} }
                }
            }
        }
    }
}

/// One side's presses of a row, placed by time into the side's window
fn track(letter: &'static str, marks: &[CastMark], start: f32, span: f32) -> Element {
    rsx! {
        div { class: "compare-tl-track compare-{letter}",
            for (i, m) in marks.iter().enumerate() {
                span {
                    key: "{i}",
                    class: "compare-tl-mark",
                    title: "{display_name(m.ability_id, &m.ability_name)} · {format_duration_f32(m.time_secs - start)}",
                    style: "left: {(m.time_secs - start) / span * 100.0}%",
                    AbilityIcon { ability_id: display_id(m.ability_id), size: ICON_PX }
                }
            }
        }
    }
}

fn marks_of<'a>(rows: &'a [CastRow], name: Option<&str>) -> &'a [CastMark] {
    name.and_then(|n| rows.iter().find(|r| r.name == n))
        .map_or(&[], |r| &r.marks)
}

#[component]
pub(super) fn Timeline(
    a: Shown,
    b: Shown,
    /// Who recorded each pull
    loggers: (String, String),
    /// Ranks the pairs, as in the players table
    metric: Metric,
    on_focus: EventHandler<(String, String)>,
) -> Element {
    let (a, b) = (a.data, b.data);
    let ((start_a, len_a), (start_b, len_b)) = (window_of(&a), window_of(&b));
    let span = len_a.max(len_b).max(1.0);
    // Bosses of A, then any only B logged
    let mut bosses: Vec<&str> = a.boss_casts.iter().map(|r| r.name.as_str()).collect();
    for r in &b.boss_casts {
        if !bosses.contains(&r.name.as_str()) {
            bosses.push(&r.name);
        }
    }
    // The same pairs as the players table
    let pairs = pair_players(&a.players, &b.players, |r| metric.of(r));
    rsx! {
        // One gridline per axis tick
        div { class: "compare-tl", style: "--compare-grid: {tick_step(span) / span * 100.0}%;",
            {axis(span)}
            for name in bosses {
                div { key: "boss-{name}", class: "compare-tl-row compare-tl-boss",
                    div { class: "compare-tl-label",
                        span { class: "compare-name", title: "{name}", "{name}" }
                    }
                    div { class: "compare-tl-tracks",
                        {track("A", marks_of(&a.boss_casts, Some(name)), start_a, span)}
                        {track("B", marks_of(&b.boss_casts, Some(name)), start_b, span)}
                    }
                }
            }
            for (i, (x, y, _)) in pairs.iter().enumerate() {
                div { key: "{i}", class: "compare-tl-row",
                    div {
                        // A paired row opens the two players against each other
                        class: if x.is_some() && y.is_some() { "compare-tl-label compare-open" } else { "compare-tl-label" },
                        title: if x.is_some() && y.is_some() { "Compare these two players" },
                        onclick: {
                            let pair = x.zip(*y).map(|(i, j)| (a.players[i].name.clone(), b.players[j].name.clone()));
                            move |_| {
                                if let Some(pair) = pair.clone() {
                                    on_focus.call(pair);
                                }
                            }
                        },
                        // The second name only when B's player is someone else
                        if x.map(|i| &a.players[i].name) != y.map(|j| &b.players[j].name) {
                            {player_cell_with(x.map(|i| &a.players[i]), (rating_of(&a, x.map(|i| &a.players[i])), None), logger_mark(x.map(|i| &a.players[i]), &[&loggers.0]))}
                            {player_cell_with(y.map(|j| &b.players[j]), (rating_of(&b, y.map(|j| &b.players[j])), None), logger_mark(y.map(|j| &b.players[j]), &[&loggers.1]))}
                        } else {
                            {player_cell_with(x.map(|i| &a.players[i]), (rating_of(&a, x.map(|i| &a.players[i])), rating_of(&b, y.map(|j| &b.players[j]))), logger_mark(x.map(|i| &a.players[i]), &[&loggers.0, &loggers.1]))}
                        }
                        if x.is_some() && y.is_some() {
                            i { class: "fa-solid fa-chevron-right compare-drill" }
                        }
                    }
                    div { class: "compare-tl-tracks",
                        {track("A", marks_of(&a.cooldowns, x.map(|i| a.players[i].name.as_str())), start_a, span)}
                        {track("B", marks_of(&b.cooldowns, y.map(|j| b.players[j].name.as_str())), start_b, span)}
                    }
                }
            }
        }
    }
}
