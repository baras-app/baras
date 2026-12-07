//! Box over the map with the encounter timers running at the playback time
//! and the alerts that just fired, as the timer and alert overlays showed them.

use dioxus::prelude::*;

use baras_types::formatting::{format_countdown, format_duration_ms};
use baras_types::{BOSS_GCD_SECS, NEXT_PICK_SECS, ReplayTimer, ReplayTimerEnd};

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

/// Asks for the fight's timers the first time the box or the drawer is shown
pub(super) fn use_timer_replay(state: &ReplayState) {
    let (show_box, show_log, mut timers) = (state.show_timers, state.show_timer_log, state.timers);
    let encounter_idx = state.encounter_idx;
    let mut asked = use_signal(|| false);
    use_effect(move || {
        if !(show_box() || show_log()) || *asked.peek() {
            return;
        }
        asked.set(true);
        spawn(async move {
            let replayed = match encounter_idx {
                Some(idx) => api::query_replay_timers(idx).await,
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
    let alerts: Vec<_> = replayed
        .alerts
        .iter()
        .enumerate()
        .filter(|(_, alert)| alert.t <= t && t < alert.t + ALERT_SECS)
        .collect();
    let timers: Vec<_> = replayed
        .timers
        .iter()
        .enumerate()
        // A restarted one goes at once: its next run is already listed
        .filter(|(_, timer)| {
            let linger = match timer.ended {
                ReplayTimerEnd::Restarted => 0.0,
                ReplayTimerEnd::Removed => DROP_SECS,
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
    let slots = slots(timers, t);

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
            for slot in slots {
                div {
                    key: "{slot.rows[0].0}",
                    class: "replay-timer-slot",
                    class: if slot.tied { "tied" },
                    class: if slot.next { "next" },
                    class: if slot.rows.len() > 1 { "shared" },
                    if slot.rows.len() > 1 {
                        span { class: "replay-meter-value replay-timer-slot-time",
                            {format!("~{}", format_countdown(slot.time(), "", "0", state.european))}
                        }
                    }
                    for (index, timer, left) in slot.rows.iter().copied() {
                        // a dropped ability: an X in the slot for one GCD
                        if timer.ended == ReplayTimerEnd::Removed && t >= timer.stop {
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
    }
}

/// One bar, or the bars sharing a slot in the boss model: a block on one countdown
struct Slot<'a> {
    /// Soonest first
    rows: Vec<(usize, &'a ReplayTimer, f32)>,
    tied: bool,
    /// The boss's next cast, or one of these is
    next: bool,
}

impl Slot<'_> {
    /// The block's countdown: its soonest bar still counting (zero once all are held)
    fn time(&self) -> f32 {
        self.rows
            .iter()
            .map(|row| row.2)
            .find(|left| *left > 0.0)
            .unwrap_or(0.0)
    }
}

/// Soonest first; bars sharing a slot stay together at the soonest one's place (as on the overlay)
fn slots<'a>(mut timers: Vec<(usize, &'a ReplayTimer, f32)>, t: f32) -> Vec<Slot<'a>> {
    let tie = |timer: &ReplayTimer| if t < timer.stop { timer.tie_at(t) } else { 0 };
    let place = |timers: &[(usize, &ReplayTimer, f32)], row: &(usize, &ReplayTimer, f32)| match tie(row.1) {
        0 => row.2,
        id => timers
            .iter()
            .filter(|other| tie(other.1) == id)
            .fold(f32::INFINITY, |soonest, other| soonest.min(other.2)),
    };
    let places: Vec<(usize, f32)> = timers.iter().map(|row| (row.0, place(&timers, row))).collect();
    let at = |index: usize| places.iter().find(|p| p.0 == index).map_or(0.0, |p| p.1);
    timers.sort_by(|a, b| {
        at(a.0)
            .total_cmp(&at(b.0))
            .then(tie(a.1).cmp(&tie(b.1)))
            .then(a.2.total_cmp(&b.2))
            .then(a.0.cmp(&b.0))
    });
    let next = timers
        .iter()
        .filter(|row| row.1.model && t < row.1.stop && row.2 <= NEXT_PICK_SECS)
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|row| (row.0, tie(row.1)));
    let mut slots: Vec<Slot> = Vec::new();
    for row in timers {
        let id = tie(row.1);
        let is_next = next.is_some_and(|(index, next_tie)| index == row.0 || (id != 0 && id == next_tie));
        match slots.last_mut() {
            Some(slot) if id != 0 && slot.tied && tie(slot.rows[0].1) == id => slot.rows.push(row),
            _ => slots.push(Slot {
                rows: vec![row],
                tied: id != 0,
                next: is_next,
            }),
        }
    }
    // a block is one shared timer: every bar in it shows the block's time
    for slot in slots.iter_mut().filter(|slot| slot.rows.len() > 1) {
        let time = slot.time();
        for row in slot.rows.iter_mut().filter(|row| t < row.1.stop) {
            row.2 = time;
        }
    }
    slots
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
