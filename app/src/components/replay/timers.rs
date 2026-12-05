//! Box over the map with the encounter timers running at the playback time
//! and the alerts that just fired, as the timer and alert overlays showed them.

use dioxus::prelude::*;

use baras_types::formatting::{format_countdown, format_duration_ms};
use baras_types::{BOSS_GCD_SECS, ReplayTimerEnd, slot_order};

use super::ReplayState;
use super::floating::{FloatBox, Floating};
use crate::api;
use crate::components::ability_icon::AbilityIcon;

/// How long an alert stays up
pub(super) const ALERT_SECS: f32 = 3.0;
/// How long a timer that ran out or was canceled stays listed, with the time it ended at
const ENDED_SECS: f32 = 3.0;
/// How long a dropped ability's X stays in its slot (one boss GCD), as on the overlay
const DROP_SECS: f32 = 1.5;

pub(super) fn rgb([r, g, b, _]: [u8; 4]) -> String {
    format!("rgb({r}, {g}, {b})")
}

/// A light bar colour, which gets a dark window outline (same rule as the overlay)
fn is_light([r, g, b, _]: [u8; 4]) -> bool {
    0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 > 0.6 * 255.0
}

/// Asks for the fight's timers the first time the box or the drawer is shown, and again when
/// the smoothed/raw toggle changes: its lines are replayed for them. The toggle starts at the
/// user's "Smooth model-driven bars" setting
pub(super) fn use_timer_replay(state: &ReplayState) {
    let (show_box, show_log, mut timers) = (state.show_timers, state.show_timer_log, state.timers);
    let mut smoothed = state.smoothed;
    let encounter_idx = state.encounter_idx;
    let mut asked = use_signal(|| None::<bool>);
    use_effect(move || {
        let wanted = smoothed();
        if !(show_box() || show_log()) || (wanted.is_some() && *asked.peek() == wanted) {
            return;
        }
        let Some(mode) = wanted else {
            spawn(async move {
                let setting = api::get_config()
                    .await
                    .is_some_and(|c| c.timer_display.smooth_model_bars);
                smoothed.set(Some(setting));
            });
            return;
        };
        asked.set(Some(mode));
        spawn(async move {
            let replayed = match encounter_idx {
                Some(idx) => api::query_replay_timers(idx, mode).await,
                None => Default::default(),
            };
            timers.set(Some(replayed));
        });
    });
}

#[component]
pub(super) fn TimerBox() -> Element {
    let state = use_context::<ReplayState>();
    let t = (state.time)();
    let replayed = state.timers.read();
    let Some(replayed) = replayed.as_ref() else {
        return rsx! {};
    };
    let smoothed = replayed.smoothed;
    let alerts: Vec<_> = replayed
        .alerts
        .iter()
        .enumerate()
        .filter(|(_, alert)| alert.t <= t && t < alert.t + ALERT_SECS)
        .collect();
    let mut timers: Vec<_> = replayed
        .timers
        .iter()
        .enumerate()
        // A restarted one goes at once: its next run is already listed
        .filter(|(_, timer)| {
            let linger = match timer.ended {
                ReplayTimerEnd::Restarted => 0.0,
                ReplayTimerEnd::Removed if smoothed => DROP_SECS,
                _ => ENDED_SECS,
            };
            timer.start <= t && t < timer.stop + linger
        })
        .map(|(index, timer)| (index, timer, timer.end_at(t) - t))
        .filter(|(_, timer, left)| timer.show_at_secs <= 0.0 || *left <= timer.show_at_secs)
        .collect();
    if alerts.is_empty() && timers.is_empty() {
        return rsx! {};
    }
    // smoothed: bars in their last 10s keep their slot, as the overlay lists them
    let key = |timer: &baras_types::ReplayTimer, left: f32| {
        (
            smoothed.then(|| timer.near_since(t).map(|since| t - since)).flatten(),
            left,
        )
    };
    timers.sort_by(|a, b| slot_order(key(a.1, a.2), key(b.1, b.2)));

    rsx! {
        Floating { which: FloatBox::Timers, class: "replay-timers",
            for (index, alert) in alerts {
                div {
                    key: "alert-{index}",
                    class: "replay-timer-alert",
                    style: alert.color.map(|c| format!("color: {}", rgb(c))),
                    "{alert.text}"
                }
            }
            for (index, timer, left) in timers {
                // a dropped ability: an X in the slot for one GCD
                if smoothed && timer.ended == ReplayTimerEnd::Removed && t >= timer.stop {
                    div {
                        key: "{index}",
                        class: "replay-meter-row replay-timer-cross",
                        title: "Not coming",
                        // held still where it was dropped
                        div {
                            class: "replay-meter-bar",
                            style: "width: {fill(timer.show_at_secs, timer.end_at(timer.stop) - timer.start, timer.end_at(timer.stop) - timer.stop):.1}%; background: {rgb(timer.color)}",
                        }
                        if let Some(id) = timer.icon_ability_id {
                            AbilityIcon { ability_id: id as i64, size: 14 }
                        }
                        span { class: "replay-meter-name", "{timer.name}" }
                        span { class: "replay-meter-value", "✕" }
                    }
                } else {
                    div {
                        key: "{index}",
                        class: "replay-meter-row",
                        class: if t >= timer.stop { "replay-timer-ended" },
                        class: if t >= timer.stop && timer.ended.label().is_some() { "canceled" },
                        title: if t >= timer.stop { timer.ended.label() },
                        div {
                            class: "replay-meter-bar",
                            // The bar empties over the time the timer is on show
                            style: "width: {fill(timer.show_at_secs, timer.end_at(t) - timer.start, left):.1}%; background: {rgb(timer.color)}",
                        }
                        if timer.window_secs > 0.0 && t < timer.stop {
                            div {
                                class: if is_light(timer.color) { "replay-timer-window light" } else { "replay-timer-window" },
                                style: "width: {fill(timer.show_at_secs, timer.end_at(t) - timer.start, timer.window_secs):.1}%; --cell: {100.0 * BOSS_GCD_SECS / timer.window_secs:.2}%",
                            }
                        }
                        if let Some(id) = timer.icon_ability_id {
                            AbilityIcon { ability_id: id as i64, size: 14 }
                        }
                        span { class: "replay-meter-name", "{timer.name}" }
                        span { class: "replay-meter-value",
                            if t >= timer.stop {
                                "{format_duration_ms(timer.stop)}"
                            } else {
                                {
                                    // a bar with a window counts to an approximate time
                                    let approx = if timer.window_secs > 0.0 && left > 0.0 { "~" } else { "" };
                                    let time = format_countdown(
                                        left,
                                        "",
                                        if timer.upcoming { "~0" } else { "Ready" },
                                        state.european,
                                    );
                                    format!("{approx}{time}")
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Share of the bar left, in percent
fn fill(show_at_secs: f32, duration: f32, left: f32) -> f32 {
    let total = if show_at_secs > 0.0 { show_at_secs } else { duration };
    if total > 0.0 {
        (left / total).clamp(0.0, 1.0) * 100.0
    } else {
        0.0
    }
}
