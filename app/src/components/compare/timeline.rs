//! Timelines of the Compare pop-up. Raid: boss casts, then one row per paired
//! player with their cooldown presses. Player: the two rotations, press by press.

use dioxus::prelude::*;

use baras_types::formatting::format_duration_f32;
use baras_types::{CastMark, CastRow, CompareSideData, pair_players};

use super::Shown;
use super::numbers::player_cell;
use crate::components::ability_icon::AbilityIcon;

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
            div { class: "compare-tl-tracks compare-tl-axis",
                for i in 0..=ticks {
                    span { key: "{i}", style: "left: {i as f32 * step / span * 100.0}%", {format_duration_f32(i as f32 * step)} }
                }
            }
        }
    }
}

/// Seconds of the fight on one row of the rotation
const ROW_SECS: f32 = 30.0;
/// Seconds between gridlines on a row
const GRID_SECS: f32 = 5.0;
const GCD_PX: u32 = 24;
const WEAVE_PX: u32 = 16;

/// One side's presses that fall on a row: GCD presses on the line, weaves raised above it
fn strip(letter: &'static str, marks: &[CastMark], start: f32, from: f32) -> Element {
    let on_row = marks
        .iter()
        .filter(move |m| (from..from + ROW_SECS).contains(&(m.time_secs - start)));
    rsx! {
        div { class: "compare-rot-strip compare-{letter}",
            for (i, m) in on_row.enumerate() {
                span {
                    key: "{i}",
                    class: if m.off_gcd { "compare-rot-press compare-rot-weave" } else { "compare-rot-press" },
                    title: "{m.ability_name} · {format_duration_f32(m.time_secs - start)}",
                    style: "left: {(m.time_secs - start - from) / ROW_SECS * 100.0}%",
                    AbilityIcon { ability_id: m.ability_id, size: if m.off_gcd { WEAVE_PX } else { GCD_PX } }
                }
            }
        }
    }
}

/// Both players' presses in order, the first above the second, wrapped into
/// rows of `ROW_SECS` so every press keeps its icon
#[component]
pub(super) fn Rotation(
    a: Vec<CastMark>,
    b: Vec<CastMark>,
    start_a: f32,
    len_a: f32,
    start_b: f32,
    len_b: f32,
) -> Element {
    let rows = (len_a.max(len_b) / ROW_SECS).ceil().max(1.0) as u32;
    rsx! {
        div { class: "compare-rot", style: "--compare-grid: {GRID_SECS / ROW_SECS * 100.0}%;",
            for k in 0..rows {
                div { key: "{k}", class: "compare-rot-row",
                    span { class: "compare-rot-time", {format_duration_f32(k as f32 * ROW_SECS)} }
                    div { class: "compare-rot-strips",
                        {strip("A", &a, start_a, k as f32 * ROW_SECS)}
                        {strip("B", &b, start_b, k as f32 * ROW_SECS)}
                    }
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
                    title: "{m.ability_name} · {format_duration_f32(m.time_secs - start)}",
                    style: "left: {(m.time_secs - start) / span * 100.0}%",
                    AbilityIcon { ability_id: m.ability_id, size: ICON_PX }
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
pub(super) fn Timeline(a: Shown, b: Shown, on_focus: EventHandler<(String, String)>) -> Element {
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
    // The same pairs as the Numbers table, highest DPS first
    let pairs = pair_players(&a.players, &b.players, |r| r.dps);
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
                        {player_cell(x.map(|i| &a.players[i]))}
                        // The second name only when B's player is someone else
                        if x.map(|i| &a.players[i].name) != y.map(|j| &b.players[j].name) {
                            {player_cell(y.map(|j| &b.players[j]))}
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
