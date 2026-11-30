//! Where a run's time went: one bar across the run's time in the instance
//! (else from the clock start to the last pull). Boss pulls are coloured by
//! result, trash fights have their own colour, and what is left is downtime.
//! A checkered flag shows where the run's clock started: the start line
//! where one exists, else the first pull.

use dioxus::prelude::*;

use baras_types::history::{RunDetail, iso_to_ms};

use super::run_detail::fmt_secs;
use crate::components::use_file_opener;

fn clock_at(ms: i64) -> String {
    let secs = ms.div_euclid(1000).rem_euclid(86_400) as u32;
    crate::display::clock(crate::display::clock_12h(), secs / 3600, secs / 60 % 60, "")
}

#[component]
pub(super) fn RunTimeline(detail: RunDetail) -> Element {
    let opener = use_file_opener();
    let run = &detail.run;
    let timer_ms = (!run.timer.from_first_pull)
        .then(|| iso_to_ms(&run.timer.started))
        .flatten();
    let last_pull = detail
        .pulls
        .iter()
        .map(|p| p.start_ms + p.duration_seconds * 1000)
        .max()
        .unwrap_or(run.start_ms);
    let (start_ms, end_ms) = match (detail.entered_ms, run.instance_secs) {
        (Some(s), Some(secs)) => (s, s + secs * 1000),
        _ => (timer_ms.unwrap_or(run.start_ms), last_pull),
    };
    let total = (end_ms - start_ms).max(1) as f64;
    let pct = move |ms: i64| ms as f64 * 100.0 / total;

    // Pulls and trash fights in time order, downtime between them. A pull
    // whose log is on disk or archived carries its index, so it can be opened.
    let mut fights: Vec<(i64, i64, &'static str, String, Option<usize>)> = detail
        .pulls
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let (class, what) = if p.success { ("kill", "Kill") } else { ("wipe", "Wipe") };
            let (open, hint) = if p.path.is_some() {
                (Some(i), " · click to open")
            } else if p.archived {
                (Some(i), " · click to restore & open")
            } else {
                (None, "")
            };
            let title = format!("{} · {what} · {}{hint}", p.boss, fmt_secs(p.duration_seconds));
            (p.start_ms, p.duration_seconds * 1000, class, title, open)
        })
        .chain(detail.trash.iter().map(|t| {
            let deaths = if t.deaths > 0 {
                format!(" · {} deaths", t.deaths)
            } else {
                String::new()
            };
            (
                t.start_ms,
                t.secs * 1000,
                "trash",
                format!("Trash · {}{deaths}", fmt_secs(t.secs)),
                None,
            )
        }))
        .collect();
    fights.sort_by_key(|f| f.0);
    // The clock starts at the start line (Dxun, R-4), else at the first pull
    // (older operations, and tiers without a timed run)
    let clock_ms = timer_ms.unwrap_or(run.start_ms);
    // The clock stops at the final kill (or the last pull's end)
    let clock_end = clock_ms + run.timer.elapsed_secs * 1000;
    type Seg = (f64, &'static str, String, Option<usize>);
    let mut segs: Vec<Seg> = Vec::new();
    // Out-of-combat stretches: only those while the clock ran are downtime,
    // matching the Downtime card
    let gap = |segs: &mut Vec<Seg>, from: i64, to: i64| {
        let a = clock_ms.clamp(from, to);
        let b = clock_end.clamp(a, to);
        for (x, y, class, what) in [
            (from, a, "gap pre", "Before the timer"),
            (a, b, "gap", "Downtime"),
            (b, to, "gap pre", "After the timer"),
        ] {
            if y > x {
                segs.push((
                    pct(y - x),
                    class,
                    format!("{what} · {}", fmt_secs((y - x) / 1000)),
                    None,
                ));
            }
        }
    };
    let mut cursor = start_ms;
    for (at, dur, class, title, open) in fights {
        // Clipped to the bar so the segments never add past its width
        let end = (at + dur).min(end_ms);
        let at = at.max(cursor);
        if end <= at {
            continue;
        }
        if at > cursor {
            gap(&mut segs, cursor, at);
        }
        segs.push((pct(end - at), class, title, open));
        cursor = end;
    }
    if end_ms > cursor {
        gap(&mut segs, cursor, end_ms);
    }
    let has_pre = segs.iter().any(|s| s.1 == "gap pre");
    let has_kill = detail.pulls.iter().any(|p| p.success);
    let has_wipe = detail.pulls.iter().any(|p| !p.success);
    let marker = (clock_ms >= start_ms && clock_ms < end_ms).then(|| {
        let title = if timer_ms.is_some() {
            format!("Timer started at the start line, {}", clock_at(clock_ms))
        } else {
            format!("Timer runs from the first pull, {}", clock_at(clock_ms))
        };
        (pct(clock_ms - start_ms), title)
    });

    // Elapsed-time ticks: the coarsest step that still gives a few labels.
    // A span past the largest step (bad timestamps) still gets ~8 ticks.
    let total_secs = (end_ms - start_ms) / 1000;
    let step = [60, 300, 600, 900, 1800, 3600, 7200]
        .into_iter()
        .find(|s| total_secs / s <= 8)
        .unwrap_or_else(|| (total_secs / 8).max(1));
    let ticks: Vec<(f64, String)> = (0..=total_secs / step)
        .map(|i| (pct(i * step * 1000), fmt_secs(i * step)))
        .collect();
    let has_trash = !detail.trash.is_empty();

    rsx! {
        div { class: "run-timeline",
            if let Some((left, title)) = &marker {
                div { class: "run-timeline-flags",
                    span { class: "run-timer-flag", style: "left: {left}%", title: "{title}",
                        i { class: "fa-solid fa-flag-checkered" }
                    }
                }
            }
            div { class: "run-timeline-bar",
                for (i, (w, class, title, open)) in segs.iter().enumerate() {
                    if let Some(row) = open.and_then(|idx| detail.pulls.get(idx)) {
                        {
                            let (path, filename, id) = (row.path.clone(), row.filename.clone(), row.encounter_id);
                            rsx! {
                                div { key: "{i}", class: "run-seg {class} openable", style: "flex-basis: {w}%", title: "{title}",
                                    onclick: move |_| {
                                        if opener.busy() {
                                            return;
                                        }
                                        match path.clone() {
                                            Some(p) => opener.open(p, Some(id)),
                                            None => opener.restore_and_open(filename.clone(), Some(id)),
                                        }
                                    },
                                }
                            }
                        }
                    } else {
                        div { key: "{i}", class: "run-seg {class}", style: "flex-basis: {w}%", title: "{title}" }
                    }
                }
                if let Some((left, title)) = &marker {
                    div { class: "run-timer-mark", style: "left: {left}%", title: "{title}" }
                }
            }
            div { class: "run-timeline-ticks",
                for (left, label) in ticks.iter() {
                    span { class: "run-tick", style: "left: {left}%", "{label}" }
                }
            }
            div { class: "run-timeline-axis",
                span { "{clock_at(start_ms)} → {clock_at(end_ms)} · {fmt_secs(total_secs)} total" }
                span { class: "run-timeline-legend",
                    if has_kill {
                        span { class: "run-seg kill" } " kill "
                    }
                    if has_wipe {
                        span { class: "run-seg wipe" } " wipe "
                    }
                    if has_trash {
                        span { class: "run-seg trash" } " trash "
                    }
                    span { class: "run-seg gap" } " downtime "
                    if has_pre {
                        span { class: "run-seg gap pre" } " off the clock "
                    }
                    if marker.is_some() {
                        i { class: "fa-solid fa-flag-checkered run-timer-key" }
                        " timer start"
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::clock_at;

    #[test]
    fn clock_of_ms() {
        assert_eq!(
            clock_at(baras_types::history::iso_to_ms("2026-11-27T21:05:09").unwrap()),
            "21:05"
        );
    }
}
