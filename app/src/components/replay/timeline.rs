//! The replay's scrubber: phases as bands on the bar with their names under
//! it, deaths as marks over it, and a playhead. Click or drag to seek; click a
//! death to land before it, a phase name to land on its start. A time range
//! selected in the explorer is the part that plays; the rest is dimmed.

use dioxus::prelude::*;

use baras_types::{PhaseSegment, ReplayEntityKind};

use super::{DEATH_LEAD_SECS, ReplayState};

const TIMELINE_ID: &str = "replay-timeline";
/// Rows the phase names can be spread over when they do not fit side by side
const LANES: usize = 2;
/// Sizes assumed when deciding which names fit side by side: a bar no
/// narrower than this, and this much per letter plus padding
const ASSUMED_BAR_PX: f32 = 600.0;
const LETTER_PX: f32 = 6.5;
const LABEL_PAD_PX: f32 = 12.0;

fn mmss(secs: f32) -> String {
    format!("{}:{:02}", (secs / 60.0) as u32, (secs % 60.0) as u32)
}

/// Playback time under a pointer position, from where it is over the bar
fn time_at(client_x: f64, duration: f32) -> Option<f32> {
    let bar = web_sys::window()?.document()?.get_element_by_id(TIMELINE_ID)?;
    let rect = bar.get_bounding_client_rect();
    let share = ((client_x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
    Some(share as f32 * duration)
}

/// Where a phase's name goes under the bar, in percent of its width
#[derive(Clone, Copy)]
struct LabelSlot {
    lane: usize,
    left: f32,
    /// Room until the next name in the same lane
    width: f32,
    /// Moved left of the phase's start to stay inside the bar
    shifted: bool,
}

/// A slot per phase: each name starts under its phase and takes the first
/// lane that is free there, or the one that frees soonest (the name before it
/// is then cut short).
fn label_slots(phases: &[PhaseSegment], duration: f32) -> Vec<LabelSlot> {
    let mut free = [0.0f32; LANES];
    let mut last: [Option<usize>; LANES] = [None; LANES];
    let mut slots: Vec<LabelSlot> = Vec::with_capacity(phases.len());
    for phase in phases {
        let start = (phase.start_secs / duration * 100.0).clamp(0.0, 100.0);
        let needed = (phase.phase_name.chars().count() as f32 * LETTER_PX + LABEL_PAD_PX) / ASSUMED_BAR_PX * 100.0;
        let left = start.min(100.0 - needed).max(0.0);
        let lane = (0..LANES)
            .find(|l| free[*l] <= left)
            .unwrap_or_else(|| (0..LANES).min_by(|a, b| free[*a].total_cmp(&free[*b])).unwrap_or(0));
        if let Some(before) = last[lane] {
            slots[before].width = (left - slots[before].left).max(0.0);
        }
        free[lane] = left + needed;
        last[lane] = Some(slots.len());
        slots.push(LabelSlot {
            lane,
            left,
            width: 100.0 - left,
            shifted: left < start,
        });
    }
    slots
}

#[component]
pub(super) fn Timeline() -> Element {
    let state = use_context::<ReplayState>();
    let ReplayState {
        time,
        player,
        mut highlight,
        range,
        ..
    } = state.clone();
    let duration = state.loaded.data.duration_secs.max(0.001);
    let pct = move |t: f32| (t / duration * 100.0).clamp(0.0, 100.0);
    let mut dragging = use_signal(|| false);
    let seek = move |t: f32| {
        if let Some(player) = player.read().as_ref() {
            player.seek(t);
        }
    };
    // Fixed for the fight: (time, entity id, name) per player death
    let deaths = use_hook(|| {
        let deaths: Vec<(f32, i64, String)> = state
            .loaded
            .data
            .entities
            .iter()
            .filter(|e| e.kind == ReplayEntityKind::Player)
            .flat_map(|e| e.dead.iter().map(|(at, _)| (*at, e.id, e.name.clone())))
            .collect();
        std::rc::Rc::new(deaths)
    });
    let slots = use_hook(|| std::rc::Rc::new(label_slots(&state.phases, duration)));
    let lanes = slots.iter().map(|s| s.lane + 1).max().unwrap_or(0);
    let now = time();

    rsx! {
        div {
            id: TIMELINE_ID,
            class: "replay-timeline",
            onmousedown: move |e| {
                dragging.set(true);
                if let Some(t) = time_at(e.client_coordinates().x, duration) {
                    seek(t);
                }
            },
            onmousemove: move |e| {
                if dragging()
                    && let Some(t) = time_at(e.client_coordinates().x, duration)
                {
                    seek(t);
                }
            },
            onmouseup: move |_| dragging.set(false),
            onmouseleave: move |_| dragging.set(false),
            if !deaths.is_empty() {
                div { class: "replay-timeline-lane",
                    for (i, (at, id, name)) in deaths.iter().cloned().enumerate() {
                        i {
                            key: "{i}",
                            class: "fa-solid fa-skull replay-death",
                            style: "left: {pct(at)}%",
                            title: "{name} died at {mmss(at)}",
                            // Its own click: not a seek to the exact spot
                            onmousedown: move |e| e.stop_propagation(),
                            onclick: move |_| {
                                seek((at - DEATH_LEAD_SECS).max(0.0));
                                highlight.set(Some(id));
                            },
                        }
                    }
                }
            }
            div { class: "replay-track",
                for (i, phase) in state.phases.iter().enumerate() {
                    div {
                        key: "{i}",
                        class: if i % 2 == 0 { "replay-phase" } else { "replay-phase alt" },
                        style: "left: {pct(phase.start_secs)}%; width: {pct(phase.end_secs) - pct(phase.start_secs)}%",
                        title: "{phase.phase_name} ({mmss(phase.start_secs)} to {mmss(phase.end_secs)})",
                    }
                }
                for (i, (at, ..)) in deaths.iter().enumerate() {
                    div { key: "d{i}", class: "replay-death-line", style: "left: {pct(*at)}%" }
                }
                if let Some((from, to)) = range() {
                    div { class: "replay-loop-out", style: "left: 0; width: {pct(from)}%" }
                    div { class: "replay-loop-out", style: "left: {pct(to)}%; right: 0" }
                }
                div { class: "replay-playhead", style: "left: {pct(now)}%" }
            }
            for lane in 0..lanes {
                div { key: "l{lane}", class: "replay-timeline-lane",
                    for (i, (phase, slot)) in state.phases.iter().zip(slots.iter()).enumerate() {
                        if slot.lane == lane {
                            {
                                let start = phase.start_secs;
                                rsx! {
                                    span {
                                        key: "{i}",
                                        class: "replay-phase-label",
                                        class: if slot.shifted { "shifted" },
                                        class: if now >= start && now < phase.end_secs { "current" },
                                        style: "left: {slot.left}%; max-width: {slot.width}%",
                                        title: "{phase.phase_name} ({mmss(start)} to {mmss(phase.end_secs)})",
                                        onmousedown: move |e| e.stop_propagation(),
                                        onclick: move |_| seek(start),
                                        "{phase.phase_name}"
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
