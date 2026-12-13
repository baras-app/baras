//! Top of the Compare pop-up: how much of each pull is compared, and the
//! phase strips of both pulls on one time axis, where a phase is picked.

use dioxus::prelude::*;

use baras_types::formatting::format_duration_f32;
use baras_types::{CompareCut, EncounterTimeline, PhaseSegment};

use super::Shown;
use super::rotation::{VIEW_SECS, view_start};
use crate::components::phase_timeline::phase_color;

/// The slider never cuts shorter than this
const MIN_CUT_SECS: f32 = 10.0;

/// How much of each pull is compared: the phase picked on the strips, if any,
/// and how far into it (or into the pulls) both run; the slider's end is the
/// whole phase or pull. Clear goes back to the whole pulls.
#[component]
pub(super) fn CutBar(cut: Signal<CompareCut>, a: EncounterTimeline, b: EncounterTimeline) -> Element {
    // Follows the thumb while dragging; the cut itself changes on release.
    // Above every early return: hooks run in the same order on every render
    let mut dragging = use_signal(|| None::<f32>);
    let current = cut();
    let phase = match &current {
        CompareCut::Phase { phase_id, instance, .. } => Some((phase_id.clone(), *instance)),
        _ => None,
    };
    // What the slider runs along: each side's run of the phase, else each pull
    let run_len = |t: &EncounterTimeline| match &phase {
        Some((id, n)) => t
            .phases
            .iter()
            .find(|p| &p.phase_id == id && p.instance == *n)
            .map_or(0.0, |p| p.end_secs.min(t.duration_secs) - p.start_secs),
        None => t.duration_secs,
    };
    let shorter = run_len(&a).min(run_len(&b)).floor();
    let up_to = match &current {
        CompareCut::UpTo { secs } => Some(*secs),
        CompareCut::Phase { up_to, .. } => *up_to,
        CompareCut::WholePull => None,
    };
    let shown = dragging().or(up_to).unwrap_or(shorter).min(shorter);
    let whole = if phase.is_some() { "Whole Phase" } else { "Whole Pull" };
    let name = phase.as_ref().map(|(id, n)| {
        let name = a
            .phases
            .iter()
            .find(|p| &p.phase_id == id && p.instance == *n)
            .map_or(id.clone(), |p| p.phase_name.clone());
        if *n > 1 { format!("{name} {n}") } else { name }
    });
    rsx! {
        div { class: "compare-cut",
            if let Some(name) = name {
                span { class: "compare-ctl-label", "Phase" }
                span { "{name}" }
            }
            if shorter > MIN_CUT_SECS {
                label { class: "compare-upto",
                    span { class: "compare-ctl-label", "Up To" }
                    input {
                        r#type: "range",
                        title: "Cut both at the same time in",
                        min: "{MIN_CUT_SECS}",
                        max: "{shorter}",
                        step: "1",
                        value: "{shown}",
                        oninput: move |e| dragging.set(e.value().parse().ok()),
                        onchange: {
                            let phase = phase.clone();
                            move |e: FormEvent| {
                                dragging.set(None);
                                let Ok(secs) = e.value().parse::<f32>() else { return };
                                let secs = (secs < shorter).then_some(secs);
                                cut.set(match phase.clone() {
                                    Some((phase_id, instance)) => CompareCut::Phase { phase_id, instance, up_to: secs },
                                    None => secs.map_or(CompareCut::WholePull, |secs| CompareCut::UpTo { secs }),
                                });
                            }
                        },
                    }
                    span { class: "compare-upto-time",
                        if shown < shorter { "{format_duration_f32(shown)}" } else { "{whole}" }
                    }
                }
            }
            if current != CompareCut::WholePull {
                button {
                    class: "btn btn-xs",
                    title: "Back to the whole of each pull",
                    onclick: move |_| cut.set(CompareCut::WholePull),
                    i { class: "fa-solid fa-xmark" }
                    " Clear"
                }
            }
        }
    }
}

/// Start and length of a side's window
fn window_of(s: &Shown) -> (f32, f32) {
    s.data.window.map_or((0.0, 0.0), |w| (w.start, w.end - w.start))
}

/// The phase strips of both pulls. With `scrub` (the player view) they move
/// the rotation's window instead of picking a phase: it is outlined on each.
#[component]
pub(super) fn Strips(
    a: Shown,
    b: Shown,
    on_phase: EventHandler<(String, i64)>,
    /// The phase run compared, if one is
    #[props(default)]
    picked: Option<(String, i64)>,
    #[props(default)] scrub: Option<Signal<f32>>,
) -> Element {
    let scale = a
        .data
        .timeline
        .duration_secs
        .max(b.data.timeline.duration_secs)
        .max(1.0);
    let minutes = (scale / 60.0).floor() as u32;
    // Only a phase run both pulls reached can be compared
    let shared: Vec<(String, i64)> = a
        .data
        .timeline
        .phases
        .iter()
        .filter(|p| {
            b.data
                .timeline
                .phases
                .iter()
                .any(|q| q.phase_id == p.phase_id && q.instance == p.instance)
        })
        .map(|p| (p.phase_id.clone(), p.instance))
        .collect();
    let ((start_a, len_a), (start_b, len_b)) = (window_of(&a), window_of(&b));
    let len = len_a.max(len_b);
    // Where the rotation's window starts, in seconds into the compared windows
    let at = scrub.map(|s| view_start(s(), len));
    rsx! {
        div { class: "compare-strips",
            div { class: "compare-strip-pair",
                // A's phases also carry how much longer or shorter than B's they ran
                Strip { side: a.clone(), scale, shared: shared.clone(), on_phase, picked: picked.clone(), view: at.map(|t| start_a + t), versus: b.clone() }
                Strip { side: b, scale, shared, on_phase, picked, view: at.map(|t| start_b + t) }
                // Invisible over the tracks: a click or drag centers the window there
                if let (Some(mut s), Some(t)) = (scrub, at) {
                    input {
                        class: "compare-scrub",
                        r#type: "range",
                        "aria-label": "Rotation window",
                        title: "Drag to move the rotation's window",
                        min: "0",
                        max: "{scale}",
                        step: "0.5",
                        value: "{start_a + t + VIEW_SECS / 2.0}",
                        oninput: move |e| {
                            if let Ok(v) = e.value().parse::<f32>() {
                                s.set(view_start(v - start_a - VIEW_SECS / 2.0, len));
                            }
                        },
                    }
                }
            }
            div { class: "compare-axis compare-axis-strip",
                for m in 0..=minutes {
                    span { key: "{m}", style: tick_style(m as f32 * 60.0 / scale * 100.0), "{m}:00" }
                }
            }
        }
    }
}

/// Where a time label sits on an axis, `pct` along it: centered on its tick,
/// but held inside the axis at either end
pub(super) fn tick_style(pct: f32) -> String {
    let shift = match pct {
        p if p < 3.0 => 0.0,
        p if p > 97.0 => -100.0,
        _ => -50.0,
    };
    format!("left: {pct}%; transform: translateX({shift}%)")
}

#[component]
fn Strip(
    side: Shown,
    scale: f32,
    shared: Vec<(String, i64)>,
    on_phase: EventHandler<(String, i64)>,
    picked: Option<(String, i64)>,
    view: Option<f32>,
    #[props(default)] versus: Option<Shown>,
) -> Element {
    let t = &side.data.timeline;
    let len = |t: &EncounterTimeline, p: &PhaseSegment| p.end_secs.min(t.duration_secs) - p.start_secs;
    // A's length minus B's for the same run of a phase, when B has it
    let diff = |p: &PhaseSegment| {
        let o = &versus.as_ref()?.data.timeline;
        let q = o
            .phases
            .iter()
            .find(|q| q.phase_id == p.phase_id && q.instance == p.instance)?;
        let d = len(t, p) - len(o, q);
        (d.abs() >= 1.0).then(|| format!("{}{}", if d > 0.0 { "+" } else { "−" }, format_duration_f32(d.abs())))
    };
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
                            class: "phase-segment",
                            title: format!(
                                "{}: {} to {}. {}",
                                p.phase_name,
                                format_duration_f32(p.start_secs),
                                format_duration_f32(p.end_secs),
                                if picked.as_ref().is_some_and(|(id, n)| id == &p.phase_id && *n == p.instance) {
                                    "Click to compare the whole pulls again"
                                } else {
                                    "Click to compare only this phase"
                                },
                            ),
                            style: "left: {p.start_secs / t.duration_secs.max(1.0) * 100.0}%; width: {(p.end_secs - p.start_secs) / t.duration_secs.max(1.0) * 100.0}%; --seg-color: {phase_color(&p.phase_id)};",
                            disabled: !shared.iter().any(|(id, n)| id == &p.phase_id && *n == p.instance),
                            onclick: {
                                let run = (p.phase_id.clone(), p.instance);
                                move |_| on_phase.call(run.clone())
                            },
                            span { class: "compare-name", "{p.phase_name}" }
                            span { class: "compare-phase-len", "{format_duration_f32(len(t, p))}" }
                            if let Some(d) = diff(p) {
                                span { class: "compare-phase-len text-muted", "{d}" }
                            }
                        }
                    }
                }
                if win_start > 0.0 {
                    div { class: "compare-dim", style: "left: 0; width: {pct(win_start)}%" }
                }
                if win_end < t.duration_secs {
                    div { class: "compare-dim", style: "left: {pct(win_end)}%; width: {pct(t.duration_secs - win_end)}%" }
                }
                if let Some(v) = view {
                    div { class: "compare-view", style: "left: {pct(v)}%; width: {pct(VIEW_SECS)}%" }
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
