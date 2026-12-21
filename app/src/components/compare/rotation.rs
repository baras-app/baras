use dioxus::prelude::*;

use super::navigator::tick_style;

use baras_types::CastMark;
use baras_types::formatting::format_duration_f32;

use crate::components::ability_icon::AbilityIcon;
use crate::components::mirror_names::{display_id, display_name};

pub(super) const VIEW_SECS: f32 = 30.0;
const GRID_SECS: f32 = 5.0;
const GCD_PX: u32 = 24;
const WEAVE_PX: u32 = 16;
const WHEEL_SECS_PER_PX: f64 = 0.03;
const STEP_SECS: f32 = VIEW_SECS / 2.0;

/// The signal holds the last asked start, which may fall outside `len`
pub(super) fn view_start(asked: f32, len: f32) -> f32 {
    asked.clamp(0.0, (len - VIEW_SECS).max(0.0))
}

/// GCD presses on the line, weaves raised above it
fn lane(letter: &'static str, marks: &[CastMark], start: f32, at: f32, grid: &[f32]) -> Element {
    // An icon pressed just before the window still shows its right part
    let shown = marks
        .iter()
        .filter(move |m| (at - 1.5..at + VIEW_SECS).contains(&(m.time_secs - start)));
    let title = |m: &CastMark| {
        let weave = if m.off_gcd { " · Off GCD" } else { "" };
        format!(
            "{} · {}{weave}",
            display_name(m.ability_id, &m.ability_name),
            format_duration_f32(m.time_secs - start)
        )
    };
    rsx! {
        div { class: "compare-rot-strip compare-{letter}",
            for left in grid {
                span { key: "grid-{left}", class: "compare-rot-grid", style: "left: {left}%" }
            }
            for m in shown {
                span {
                    key: "{m.time_secs}-{m.ability_id}",
                    class: if m.off_gcd { "compare-rot-press compare-rot-weave" } else { "compare-rot-press" },
                    title: title(m),
                    style: "left: {(m.time_secs - start - at) / VIEW_SECS * 100.0}%",
                    AbilityIcon { ability_id: display_id(m.ability_id), size: if m.off_gcd { WEAVE_PX } else { GCD_PX } }
                }
            }
        }
    }
}

/// `at` is the window's start in seconds into the compared windows
#[component]
pub(super) fn Rotation(
    a: Vec<CastMark>,
    b: Vec<CastMark>,
    start_a: f32,
    start_b: f32,
    len: f32,
    at: Signal<f32>,
) -> Element {
    let shown_at = view_start(at(), len);
    let pct = move |secs: f32| (secs - shown_at) / VIEW_SECS * 100.0;
    let ticks: Vec<f32> = ((shown_at / GRID_SECS).ceil() as u32..=((shown_at + VIEW_SECS) / GRID_SECS).floor() as u32)
        .map(|k| k as f32 * GRID_SECS)
        .collect();
    let grid: Vec<f32> = ticks.iter().map(|&t| pct(t)).collect();
    let last = (len - VIEW_SECS).max(0.0);
    let mut step = move |by: f32| at.set(view_start(shown_at + by, len));
    rsx! {
        div { class: "compare-rot-nav",
            h4 { class: "compare-section", "Rotation" }
            button {
                class: "btn btn-xs btn-ghost",
                title: "Earlier",
                disabled: shown_at <= 0.0,
                onclick: move |_| step(-STEP_SECS),
                i { class: "fa-solid fa-chevron-left" }
            }
            span { class: "compare-rot-span",
                "{format_duration_f32(shown_at)} – {format_duration_f32((shown_at + VIEW_SECS).min(len))} of {format_duration_f32(len)}"
            }
            button {
                class: "btn btn-xs btn-ghost",
                title: "Later",
                disabled: shown_at >= last,
                onclick: move |_| step(STEP_SECS),
                i { class: "fa-solid fa-chevron-right" }
            }
            span { class: "compare-rot-key text-muted",
                span { title: "Pressed on the global cooldown", i { class: "fa-solid fa-minus" } " GCD" }
                span { title: "Pressed off the global cooldown: the smaller icons, raised", i { class: "fa-solid fa-arrow-up" } " Off GCD" }
            }
        }
        div {
            class: "compare-rot",
            title: if len > VIEW_SECS { "Scroll to move along the pull" },
            onwheel: move |e| {
                let d = e.delta().strip_units();
                let step = if d.x.abs() > d.y.abs() { d.x } else { d.y };
                if step != 0.0 && len > VIEW_SECS {
                    e.prevent_default();
                    at.set(view_start(shown_at + (step * WHEEL_SECS_PER_PX) as f32, len));
                }
            },
            div { class: "compare-axis",
                for t in ticks {
                    span { key: "{t}", style: tick_style(pct(t)), {format_duration_f32(t)} }
                }
            }
            div { class: "compare-rot-lanes",
                {lane("A", &a, start_a, shown_at, &grid)}
                {lane("B", &b, start_b, shown_at, &grid)}
            }
        }
    }
}
