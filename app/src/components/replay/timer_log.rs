//! Drawer over the replay's right column listing every encounter timer run and
//! alert of the fight in time order. A row seeks the playback to its start;
//! the rows on show at the playback time are lit.

use dioxus::prelude::*;

use baras_types::{ReplayAlert, ReplayTimer, ReplayTimerEnd};

use super::ReplayState;
use super::controls::clock;
use super::timers::{ALERT_SECS, rgb};
use crate::components::ability_icon::AbilityIcon;

enum Row<'a> {
    Timer(&'a ReplayTimer),
    Alert(&'a ReplayAlert),
}

impl Row<'_> {
    fn start(&self) -> f32 {
        match self {
            Self::Timer(timer) => timer.start,
            Self::Alert(alert) => alert.t,
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Timer(timer) => &timer.name,
            Self::Alert(alert) => &alert.text,
        }
    }

    fn is_on_at(&self, t: f32) -> bool {
        match self {
            Self::Timer(timer) => timer.start <= t && t < timer.stop,
            Self::Alert(alert) => alert.t <= t && t < alert.t + ALERT_SECS,
        }
    }
}

/// A time that seeks the playback to itself when clicked
fn time_cell(at: f32, seek: impl Fn(f32) + 'static) -> Element {
    let time = clock(at);
    rsx! {
        td {
            class: "replay-timer-log-time",
            title: "Go to {time}",
            onclick: move |_| seek(at),
            "{time}"
        }
    }
}

#[component]
pub(super) fn TimerLog() -> Element {
    let state = use_context::<ReplayState>();
    let (mut open, player) = (state.show_timer_log, state.player);
    let mut search = use_signal(String::new);
    let t = (state.time)();
    let replayed = state.timers.read();
    let needle = search().to_lowercase();
    let seek = move |at: f32| {
        if let Some(player) = player.peek().as_ref() {
            player.seek(at);
        }
    };

    let body = match replayed.as_ref() {
        None => rsx! { div { class: "replay-timer-log-note", "Replaying the fight's timers…" } },
        Some(replayed) => {
            let mut rows: Vec<Row> = replayed
                .timers
                .iter()
                .map(Row::Timer)
                .chain(replayed.alerts.iter().map(Row::Alert))
                .filter(|row| needle.is_empty() || row.name().to_lowercase().contains(&needle))
                .collect();
            rows.sort_by(|a, b| a.start().total_cmp(&b.start()));
            if rows.is_empty() {
                let note = if needle.is_empty() {
                    "No encounter timers or alerts ran in this fight"
                } else {
                    "No timer or alert matches"
                };
                rsx! { div { class: "replay-timer-log-note", "{note}" } }
            } else {
                rsx! {
                    table { class: "replay-timer-log-table",
                        thead {
                            tr {
                                th { "Start" }
                                th { "Timer" }
                                th { "Stop" }
                            }
                        }
                        tbody {
                            for (index, row) in rows.into_iter().enumerate() {
                                tr { key: "{index}", class: if row.is_on_at(t) { "on" },
                                    {time_cell(row.start(), seek)}
                                    {name_cell(&row)}
                                    match row {
                                        Row::Timer(timer) => time_cell(timer.stop, seek),
                                        Row::Alert(_) => rsx! { td {} },
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    };

    rsx! {
        div { class: "replay-timer-log",
            div { class: "replay-timer-log-header",
                span { class: "replay-cards-title", "Timer log" }
                input {
                    class: "log-search replay-timer-log-search",
                    r#type: "search",
                    placeholder: "Filter by name",
                    value: "{search}",
                    oninput: move |e| search.set(e.value()),
                }
                button {
                    class: "btn btn-xs btn-ghost",
                    title: "Close (Esc)",
                    "data-esc-close": true,
                    onclick: move |_| open.set(false),
                    i { class: "fa-solid fa-xmark" }
                }
            }
            div { class: "replay-timer-log-body", {body} }
        }
    }
}

fn name_cell(row: &Row) -> Element {
    match row {
        Row::Timer(timer) => rsx! {
            td {
                div { class: "replay-timer-log-name",
                    span { class: "replay-timer-log-swatch", style: "background: {rgb(timer.color)}" }
                    if let Some(id) = timer.icon_ability_id {
                        AbilityIcon { ability_id: id as i64, size: 14 }
                    }
                    "{timer.name}"
                    if timer.ended == ReplayTimerEnd::Canceled {
                        span { class: "replay-timer-log-canceled", "Canceled" }
                    }
                }
            }
        },
        Row::Alert(alert) => rsx! {
            td {
                // The alert's colour is drawn for a dark overlay: it marks the row as a
                // swatch, like a timer's, and the text keeps the theme's colour
                div { class: "replay-timer-log-name",
                    if let Some(color) = alert.color {
                        span { class: "replay-timer-log-swatch", style: "background: {rgb(color)}" }
                    }
                    i { class: "fa-solid fa-bell" }
                    "{alert.text}"
                }
            }
        },
    }
}
