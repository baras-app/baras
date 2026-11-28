//! The replay's scrubber: phases as bands on the bar with their names under
//! it, deaths as marks over it, and a playhead. Click or drag to seek; click a
//! death to land before it, a phase name to land on its start. A time range
//! selected in the explorer is the part that plays; the rest is dimmed.

use dioxus::prelude::*;

use baras_types::{PhaseSegment, ReplayEntityKind};

use super::{DEATH_LEAD_SECS, ReplayState};

const TIMELINE_ID: &str = "replay-timeline";
/// Rows the phase names are spread over when they do not fit side by side
const LANES: usize = 2;
/// Bar width assumed before it has been laid out
const ASSUMED_BAR_PX: f64 = 600.0;
/// Room a name needs: this much per letter, plus padding
const LETTER_PX: f32 = 6.0;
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

/// Where a phase's name goes under the bar
#[derive(Clone, Copy)]
struct LabelSlot {
    lane: usize,
    /// Percent of the bar's width
    left: f32,
    /// Moved left of the phase's start to stay inside the bar
    shifted: bool,
}

/// A slot per phase whose name has room: each name starts under its phase and
/// takes the first lane free there. A name with no room in any lane is left
/// out (its band still names it on hover), except the phase being played,
/// which is always named.
fn label_slots(phases: &[PhaseSegment], duration: f32, bar_px: f32, now: f32) -> Vec<Option<LabelSlot>> {
    let mut free = [0.0f32; LANES];
    phases
        .iter()
        .map(|phase| {
            let start = (phase.start_secs / duration * 100.0).clamp(0.0, 100.0);
            let needed = (phase.phase_name.chars().count() as f32 * LETTER_PX + LABEL_PAD_PX) / bar_px * 100.0;
            let left = start.min(100.0 - needed).max(0.0);
            let current = now >= phase.start_secs && now < phase.end_secs;
            let lane = (0..LANES).find(|l| free[*l] <= left).or(current.then_some(0))?;
            free[lane] = free[lane].max(left + needed);
            Some(LabelSlot {
                lane,
                left,
                shifted: left < start,
            })
        })
        .collect()
}

#[component]
pub(super) fn Timeline() -> Element {
    let state = use_context::<ReplayState>();
    let ReplayState {
        time, player, range, ..
    } = state.clone();
    let duration = state.loaded.data.duration_secs.max(0.001);
    let pct = move |t: f32| (t / duration * 100.0).clamp(0.0, 100.0);
    let mut dragging = use_signal(|| false);
    let select_state = state.clone();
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
    let now = time();
    // Follows the bar's real width, so the names are fitted again when it changes
    let mut bar_px = use_signal(|| ASSUMED_BAR_PX);
    let slots = label_slots(&state.phases, duration, bar_px() as f32, now);
    // Playback time under the pointer
    let mut hover = use_signal(|| None::<f32>);
    let lanes = slots.iter().flatten().map(|s| s.lane + 1).max().unwrap_or(0);

    rsx! {
        div {
            id: TIMELINE_ID,
            class: "replay-timeline",
            onresize: move |e| {
                if let Ok(size) = e.get_border_box_size()
                    && size.width > 0.0
                    && size.width != *bar_px.peek()
                {
                    bar_px.set(size.width);
                }
            },
            onmousedown: move |e| {
                dragging.set(true);
                if let Some(t) = time_at(e.client_coordinates().x, duration) {
                    seek(t);
                }
            },
            onmousemove: move |e| {
                let at = time_at(e.client_coordinates().x, duration);
                hover.set(at);
                if dragging()
                    && let Some(t) = at
                {
                    seek(t);
                }
            },
            onmouseup: move |_| dragging.set(false),
            onmouseleave: move |_| {
                dragging.set(false);
                hover.set(None);
            },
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
                            onclick: {
                                let state = select_state.clone();
                                move |_| {
                                    seek((at - DEATH_LEAD_SECS).max(0.0));
                                    state.select(id);
                                }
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
                if let Some(at) = hover() {
                    div { class: "replay-timeline-hover", style: "left: {pct(at)}%",
                        span { "{mmss(at)}" }
                    }
                }
            }
            for lane in 0..lanes {
                div { key: "l{lane}", class: "replay-timeline-lane",
                    for (i, (phase, slot)) in state.phases.iter().zip(slots.iter()).enumerate() {
                        if let Some(slot) = slot.filter(|s| s.lane == lane) {
                            {
                                let start = phase.start_secs;
                                rsx! {
                                    span {
                                        key: "{i}",
                                        class: "replay-phase-label",
                                        class: if slot.shifted { "shifted" },
                                        class: if now >= start && now < phase.end_secs { "current" },
                                        style: "left: {slot.left}%",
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
