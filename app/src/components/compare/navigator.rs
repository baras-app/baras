//! Top of the Compare pop-up: the cut control and the
//! phase strips of both pulls on one time axis.

use dioxus::prelude::*;

use baras_types::formatting::format_duration_f32;
use baras_types::{CompareCut, EncounterTimeline};

use super::Shown;
use crate::components::phase_timeline::phase_color;

/// The slider never cuts shorter than this
const MIN_CUT_SECS: f32 = 10.0;

#[component]
pub(super) fn CutControl(cut: Signal<CompareCut>, a: EncounterTimeline, b: EncounterTimeline) -> Element {
    let shorter = a.duration_secs.min(b.duration_secs);
    // First phase both pulls reached: what One Phase starts on
    let shared = a
        .phases
        .iter()
        .find(|p| b.phases.iter().any(|q| q.phase_id == p.phase_id))
        .map(|p| p.phase_id.clone());
    let current = cut();
    let up_to = match &current {
        CompareCut::SameLength { up_to } => up_to.unwrap_or(shorter).min(shorter),
        _ => shorter,
    };
    // Follows the thumb while dragging; the cut itself changes on release
    let mut dragging = use_signal(|| None::<f32>);
    let shown = dragging().unwrap_or(up_to);
    let seg = |on: bool| if on { "seg active" } else { "seg" };
    rsx! {
        div { class: "compare-cut",
            div { class: "filter-pills",
                button {
                    class: seg(matches!(current, CompareCut::WholePull)),
                    title: "Each pull is counted to its own end",
                    onclick: move |_| cut.set(CompareCut::WholePull),
                    "Whole Pull"
                }
                button {
                    class: seg(matches!(current, CompareCut::SameLength { .. })),
                    title: "Both pulls are cut at the same time mark",
                    onclick: move |_| cut.set(CompareCut::SameLength { up_to: None }),
                    "Same Length"
                }
                button {
                    class: seg(matches!(current, CompareCut::Phase { .. })),
                    disabled: shared.is_none(),
                    title: if shared.is_none() { "No phase that both pulls reached" } else { "Each pull's own time in one phase. Click a phase on the strips to change it" },
                    onclick: move |_| {
                        if let Some(phase_id) = shared.clone() {
                            cut.set(CompareCut::Phase { phase_id });
                        }
                    },
                    "One Phase"
                }
            }
            if matches!(current, CompareCut::SameLength { .. }) && shorter > MIN_CUT_SECS {
                label { class: "compare-upto",
                    "Up To"
                    input {
                        r#type: "range",
                        min: "{MIN_CUT_SECS}",
                        max: "{shorter.floor()}",
                        step: "1",
                        value: "{shown}",
                        oninput: move |e| dragging.set(e.value().parse().ok()),
                        onchange: move |e| {
                            dragging.set(None);
                            if let Ok(v) = e.value().parse::<f32>() {
                                let up_to = (v < shorter.floor()).then_some(v);
                                cut.set(CompareCut::SameLength { up_to });
                            }
                        },
                    }
                    span { class: "compare-upto-time", "{format_duration_f32(shown)}" }
                }
            }
        }
    }
}

#[component]
pub(super) fn Strips(a: Shown, b: Shown, on_phase: EventHandler<String>) -> Element {
    let scale = a
        .data
        .timeline
        .duration_secs
        .max(b.data.timeline.duration_secs)
        .max(1.0);
    let minutes = (scale / 60.0).floor() as u32;
    // Only a phase both pulls reached can be compared
    let shared: Vec<String> = a
        .data
        .timeline
        .phases
        .iter()
        .filter(|p| b.data.timeline.phases.iter().any(|q| q.phase_id == p.phase_id))
        .map(|p| p.phase_id.clone())
        .collect();
    rsx! {
        div { class: "compare-strips",
            Strip { side: a, scale, shared: shared.clone(), on_phase }
            Strip { side: b, scale, shared, on_phase }
            div { class: "compare-axis",
                for m in 0..=minutes {
                    span { key: "{m}", style: "left: {m as f32 * 60.0 / scale * 100.0}%", "{m}:00" }
                }
            }
        }
    }
}

#[component]
fn Strip(side: Shown, scale: f32, shared: Vec<String>, on_phase: EventHandler<String>) -> Element {
    let t = &side.data.timeline;
    let pct = move |secs: f32| secs / scale * 100.0;
    // Outside the compared window: dimmed, still readable
    let (win_start, win_end) = side.data.window.map_or((0.0, 0.0), |w| (w.start, w.end));
    rsx! {
        div { class: "compare-strip compare-{side.letter}",
            span { class: "compare-swatch" }
            div { class: "compare-track",
                div { class: "compare-pull", style: "width: {pct(t.duration_secs)}%",
                    for p in t.phases.iter() {
                        button {
                            key: "{p.phase_id}-{p.instance}",
                            class: "compare-phase",
                            title: "{p.phase_name}: {format_duration_f32(p.start_secs)} to {format_duration_f32(p.end_secs)}",
                            style: "left: {p.start_secs / t.duration_secs.max(1.0) * 100.0}%; width: {(p.end_secs - p.start_secs) / t.duration_secs.max(1.0) * 100.0}%; --compare-phase: {phase_color(&p.phase_id)};",
                            disabled: !shared.contains(&p.phase_id),
                            onclick: {
                                let id = p.phase_id.clone();
                                move |_| on_phase.call(id.clone())
                            },
                            "{p.phase_name}"
                        }
                    }
                }
                if win_start > 0.0 {
                    div { class: "compare-dim", style: "left: 0; width: {pct(win_start)}%" }
                }
                if win_end < t.duration_secs {
                    div { class: "compare-dim", style: "left: {pct(win_end)}%; width: {pct(t.duration_secs - win_end)}%" }
                }
                for (i, d) in side.data.deaths.iter().enumerate() {
                    span {
                        key: "{i}",
                        class: "compare-death",
                        title: "{d.name} died at {format_duration_f32(d.death_time_secs)}",
                        style: "left: {pct(d.death_time_secs)}%",
                    }
                }
            }
        }
    }
}
