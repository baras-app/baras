//! Playback controls under the replay canvas

use dioxus::prelude::*;

use super::ReplayState;
use super::timeline::Timeline;

const SPEEDS: [f64; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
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
fn clock(secs: f32) -> String {
    format!("{:02}:{:04.1}", (secs / 60.0) as u32, secs % 60.0)
}

#[component]
pub(super) fn Controls() -> Element {
    let state = use_context::<ReplayState>();
    let ReplayState {
        time, playing, player, ..
    } = state.clone();
    let duration = state.loaded.data.duration_secs;
    let mut speed = use_signal(|| 1.0f64);
    let mut scale = state.scale;
    let mut compact_cards = state.compact;
    let mut show_unnamed = state.show_unnamed;
    let mut show_dps = state.show_dps;
    let mut show_hps = state.show_hps;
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
                span { class: "replay-clock", "{clock(time())} / {clock(duration)}" }
                div { class: "replay-controls-gap" }
                select {
                    class: "replay-speed",
                    title: "Playback speed",
                    onchange: move |e| {
                        if let Ok(v) = e.value().parse::<f64>() {
                            speed.set(v);
                            with_player(&|p| p.set_speed(v));
                        }
                    },
                    for s in SPEEDS {
                        option { value: "{s}", selected: speed() == s, "{s}×" }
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
                label { class: "replay-option", title: "Cards show only health, target and cast; the selected card stays full",
                    input {
                        r#type: "checkbox",
                        checked: compact_cards(),
                        onchange: move |e| compact_cards.set(e.checked()),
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
                label { class: "replay-option", title: "A box on the map with each player's damage per second so far",
                    input {
                        r#type: "checkbox",
                        checked: show_dps(),
                        onchange: move |e| show_dps.set(e.checked()),
                    }
                    "DPS"
                }
                label { class: "replay-option", title: "A box on the map with each player's healing per second so far",
                    input {
                        r#type: "checkbox",
                        checked: show_hps(),
                        onchange: move |e| show_hps.set(e.checked()),
                    }
                    "HPS"
                }
            }
        }
    }
}
