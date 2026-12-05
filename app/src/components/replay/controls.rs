//! Playback controls under the replay canvas

use dioxus::prelude::*;

use super::ReplayState;
use super::loaded::RECENT_SECS;
use super::meter::Metric;
use super::timeline::Timeline;

const SPEEDS: [f64; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
/// Sizes offered for what is on the map
const UI_SCALES: [f64; 4] = [1.0, 1.25, 1.5, 2.0];
/// Seconds the step buttons and arrow keys move
const STEP_SECS: f32 = 5.0;

/// Zoom range, matching the canvas. The slider is logarithmic so each step
/// zooms by the same factor.
const MIN_SCALE: f64 = 0.1;
const MAX_SCALE: f64 = 60.0;

fn slider_to_scale(position: f64) -> f64 {
    MIN_SCALE * (MAX_SCALE / MIN_SCALE).powf(position / 100.0)
}

fn scale_to_slider(scale: f64) -> f64 {
    ((scale / MIN_SCALE).ln() / (MAX_SCALE / MIN_SCALE).ln() * 100.0).clamp(0.0, 100.0)
}

/// A combat time as mm:ss.s
pub(super) fn clock(secs: f32) -> String {
    format!("{:02}:{:04.1}", (secs / 60.0) as u32, secs % 60.0)
}

#[component]
pub(super) fn Controls() -> Element {
    let state = use_context::<ReplayState>();
    let ReplayState {
        time, playing, player, ..
    } = state.clone();
    let duration = state.loaded.data.duration_secs;
    let mut speed = state.speed;
    let mut scale = state.scale;
    let mut compact_cards = state.compact;
    let mut show_unnamed = state.show_unnamed;
    let mut ui_scale = state.ui_scale;
    let mut show_rings = state.show_rings;
    let mut show_cones = state.show_cones;
    let mut meters = state.meters;
    let mut show_timers = state.show_timers;
    let mut smoothed = state.smoothed;
    let mut show_timer_log = state.show_timer_log;
    let mut recent = state.recent;
    let with_player = move |f: &dyn Fn(&super::Player)| {
        if let Some(player) = player.read().as_ref() {
            f(player);
        }
    };

    rsx! {
        div { class: "replay-controls",
            Timeline {}
            div { class: "replay-controls-row",
                button {
                    class: "replay-play",
                    title: if playing() { "Pause (Space)" } else { "Play (Space)" },
                    "data-shortcut": "space",
                    onclick: move |_| with_player(&|p| if playing() { p.pause() } else { p.play() }),
                    i { class: if playing() { "fa-solid fa-pause" } else { "fa-solid fa-play" } }
                }
                button {
                    class: "btn btn-small replay-transport",
                    title: "Back to the start",
                    onclick: move |_| with_player(&|p| p.seek(0.0)),
                    i { class: "fa-solid fa-backward-fast" }
                }
                button {
                    class: "btn btn-small replay-transport",
                    title: "Back {STEP_SECS} seconds (Left arrow)",
                    "data-shortcut": "arrowleft",
                    onclick: move |_| with_player(&|p| p.seek((time() - STEP_SECS).max(0.0))),
                    i { class: "fa-solid fa-rotate-left" }
                    "{STEP_SECS}"
                }
                button {
                    class: "btn btn-small replay-transport",
                    title: "Forward {STEP_SECS} seconds (Right arrow)",
                    "data-shortcut": "arrowright",
                    onclick: move |_| with_player(&|p| p.seek(time() + STEP_SECS)),
                    i { class: "fa-solid fa-rotate-right" }
                    "{STEP_SECS}"
                }
                label { class: "replay-option", title: "Playback speed",
                    i { class: "fa-solid fa-gauge-high" }
                    select {
                        class: "replay-speed",
                        onchange: move |e| {
                            if let Ok(v) = e.value().parse::<f64>() {
                                speed.set(v);
                            }
                        },
                        for s in SPEEDS {
                            option { value: "{s}", selected: speed() == s, "{s}×" }
                        }
                    }
                }
                span { class: "replay-clock", "{clock(time())} / {clock(duration)}" }
                div { class: "replay-controls-gap" }
                label { class: "replay-option", title: "Size of the dots, names and boxes on the map",
                    i { class: "fa-solid fa-text-height" }
                    select {
                        class: "replay-speed",
                        onchange: move |e| {
                            if let Ok(v) = e.value().parse::<f64>() {
                                ui_scale.set(v);
                            }
                        },
                        for s in UI_SCALES {
                            option { value: "{s}", selected: ui_scale() == s, "{s}×" }
                        }
                    }
                }
                label { class: "replay-option", title: "Zoom (or use the mouse wheel over the map)",
                    i { class: "fa-solid fa-magnifying-glass" }
                    input {
                        r#type: "range",
                        min: "0",
                        max: "100",
                        step: "1",
                        value: "{scale_to_slider(scale())}",
                        oninput: move |e| {
                            if let Ok(v) = e.value().parse::<f64>() {
                                let next = slider_to_scale(v);
                                scale.set(next);
                                with_player(&|p| p.set_scale(next));
                            }
                        },
                    }
                }
                button {
                    class: "btn btn-small replay-transport",
                    title: "Back to the default zoom, recentred",
                    onclick: move |_| {
                        scale.set(1.0);
                        with_player(&|p| p.reset_view());
                    },
                    i { class: "fa-solid fa-expand" }
                }
                label { class: "replay-option", title: "Cards show only health, target and cast; the selected card stays full. A column too short for its cards does this by itself until you choose",
                    input {
                        r#type: "checkbox",
                        // Until chosen, it follows whether a column is too short for full cards
                        checked: compact_cards().unwrap_or((state.crowded)()),
                        onchange: move |e| compact_cards.set(Some(e.checked())),
                    }
                    "Compact cards"
                }
                label { class: "replay-option", title: "NPCs with no name: invisible helpers that boss mechanics are scripted on",
                    input {
                        r#type: "checkbox",
                        checked: show_unnamed(),
                        onchange: move |e| show_unnamed.set(e.checked()),
                    }
                    "Unnamed NPCs"
                }
                div { class: "replay-option",
                    "Ranges"
                    button {
                        class: if show_rings().0 { "replay-toggle active" } else { "replay-toggle" },
                        title: "Rings at 4, 10 and 30 metres round the selected player",
                        onclick: move |_| show_rings.write().0 ^= true,
                        "Player"
                    }
                    button {
                        class: if show_rings().1 { "replay-toggle active" } else { "replay-toggle" },
                        title: "Rings at 4, 10 and 30 metres round the selected enemy, measured from its edge",
                        onclick: move |_| show_rings.write().1 ^= true,
                        "Enemy"
                    }
                    button {
                        class: if show_cones() { "replay-toggle active" } else { "replay-toggle" },
                        title: "A cone in front of each boss, where a frontal attack would land (a guide, not any one ability's shape)",
                        onclick: move |_| show_cones.set(!show_cones()),
                        "Cones"
                    }
                }
                div { class: "replay-option",
                    "Timers"
                    button {
                        class: if show_timers() { "replay-toggle active" } else { "replay-toggle" },
                        title: "A box on the map with the encounter timers and alerts of the fight, as the definitions in use now run them",
                        onclick: move |_| show_timers.set(!show_timers()),
                        "Map"
                    }
                    button {
                        class: if show_timer_log() { "replay-toggle active" } else { "replay-toggle" },
                        title: "A table of every timer start, stop and cancel and every alert of the fight; a row jumps to its time",
                        onclick: move |_| show_timer_log.set(!show_timer_log()),
                        "Log"
                    }
                    button {
                        class: if smoothed() == Some(true) { "replay-toggle active" } else { "replay-toggle" },
                        title: "Replay the boss-model bars smoothed (shaded window, hold at zero, fixed slots, X when dropped) instead of the raw forecast; your live setting is unchanged",
                        onclick: move |_| smoothed.set(Some(smoothed() != Some(true))),
                        "Smooth"
                    }
                }
                div { class: "replay-option", title: "Boxes on the map listing every player",
                    "Meters"
                    for (i, metric) in Metric::ALL.into_iter().enumerate() {
                        button {
                            key: "{metric.label()}",
                            class: if meters()[i] { "replay-toggle active" } else { "replay-toggle" },
                            title: "{metric.hint()}",
                            onclick: move |_| meters.write()[i] ^= true,
                            "{metric.label()}"
                        }
                    }
                    button {
                        class: if recent() { "replay-toggle active" } else { "replay-toggle" },
                        title: "Meters show the last {RECENT_SECS} seconds instead of the whole fight so far",
                        onclick: move |_| recent.set(!recent()),
                        "{RECENT_SECS}s"
                    }
                }
            }
        }
    }
}
