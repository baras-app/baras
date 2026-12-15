//! One operation run: headline cards (time in the instance kept apart from
//! the timed-run clock), the timeline, the user's tags and note, players over
//! the whole run, and bosses in order with their pulls.

use dioxus::prelude::*;

use baras_types::formatting;
use baras_types::history::{PullRow, RunDetail, RunMeta};

use super::clears::{TierClears, timing_of};
use super::operations::{tier_class, tier_label};
use super::overview::{result_badge, short_ts};
use super::run_players::{DeathsByBoss, RunPlayers};
use super::run_timeline::RunTimeline;
use crate::api;
use crate::components::{PlayerName, ToastSeverity, use_file_opener, use_toast};

pub(super) fn fmt_secs(secs: i64) -> String {
    formatting::format_duration(secs.max(0))
}

/// "−2:10 vs median" with a faster / slower class
fn vs_median(secs: i64, median: Option<i64>) -> Option<(String, &'static str)> {
    let d = secs - median?;
    let sign = if d < 0 { "−" } else { "+" };
    let class = if d < 0 {
        "sub faster"
    } else if d > 0 {
        "sub slower"
    } else {
        "sub"
    };
    Some((format!("{sign}{} vs median", fmt_secs(d.abs())), class))
}

#[component]
pub fn RunDetailView(
    detail: Resource<Option<RunDetail>>,
    european: bool,
    known_tags: Vec<String>,
    /// The run's tier in the clears summary, for the median deltas
    tier: Option<TierClears>,
    on_change: EventHandler<()>,
) -> Element {
    let eu = european;
    let opener = use_file_opener();
    let mut toast = use_toast();
    let mut tag_input = use_signal(String::new);
    // Bosses whose pulls are unfolded (all folded by default)
    let mut open_bosses = use_signal(std::collections::HashSet::<String>::new);

    let detail_read = detail.read();
    let Some(d) = detail_read.as_ref().and_then(|d| d.as_ref()) else {
        return rsx! {
            div { class: "sidebar-empty",
                if detail_read.is_none() { p { class: "loading-late", "Loading…" } } else { p { "Select a run" } }
            }
        };
    };
    let run = &d.run;
    let hidden = run.hidden;

    // Saving tags or the note: the backend holds the meta, so send the whole thing
    let save_meta = {
        let filename = run.filename.clone();
        let start_ms = run.start_ms;
        move |meta: RunMeta| {
            let filename = filename.clone();
            spawn(async move {
                match api::set_run_meta(&filename, start_ms, &meta).await {
                    Ok(true) => on_change.call(()),
                    _ => toast.show("Failed to save run tags", ToastSeverity::Normal),
                }
            });
        }
    };
    let add_tag = {
        let tags = run.tags.clone();
        let note = run.note.clone();
        let save = save_meta.clone();
        move |value: String| {
            let value = value.trim().to_string();
            tag_input.set(String::new());
            if value.is_empty() || tags.contains(&value) {
                return;
            }
            let mut tags = tags.clone();
            tags.push(value);
            save(RunMeta {
                tags,
                note: note.clone(),
                hidden,
            });
        }
    };

    let trash_secs: i64 = d.trash.iter().map(|t| t.secs).sum();
    // Downtime is out-of-combat time on the clock: setting up before the
    // start line (or the first pull) doesn't count against the run
    let downtime_secs = {
        let start = baras_types::history::iso_to_ms(&run.timer.started).unwrap_or(run.start_ms);
        let end = start + run.timer.elapsed_secs * 1000;
        let on_clock = |at: i64, secs: i64| ((at + secs * 1000).min(end) - at.max(start)).max(0);
        let combat: i64 = d
            .pulls
            .iter()
            .map(|p| on_clock(p.start_ms, p.duration_seconds))
            .sum::<i64>()
            + d.trash.iter().map(|t| on_clock(t.start_ms, t.secs)).sum::<i64>();
        (run.timer.elapsed_secs - combat / 1000).max(0)
    };
    // Medians are over cleared runs, so only a cleared run is held to them
    let tier = tier.filter(|_| run.cleared);
    let instance_delta = run
        .instance_secs
        .and_then(|s| vs_median(s, tier.as_ref().and_then(|t| t.instance_median)));
    let timer_delta = tier
        .as_ref()
        .and_then(|t| t.median)
        .filter(|m| m.approx == timing_of(run).approx)
        .and_then(|m| vs_median(run.timer.elapsed_secs, Some(m.secs)));
    let fmt_pct = move |p: f32| formatting::format_decimal(p, 1, eu);
    let date = short_ts(&run.started);
    let my_rating = d
        .players
        .iter()
        .find(|p| p.name == run.character)
        .and_then(|p| p.item_rating);

    rsx! {
        div { class: "pull-history-header",
            div { class: "pull-history-title",
                h3 { "{run.operation}" }
                span { class: "{tier_class(&run.tier)}", {tier_label(&run.tier, run.group_size, &run.difficulty)} }
                span { class: "pull-history-operation",
                    "{date} · "
                    PlayerName { name: run.character.clone(), rating: my_rating }
                }
                if !run.server.is_empty() || !run.game_version.is_empty() {
                    span { class: "pull-history-operation", title: "Server · game patch at the time",
                        {[run.server.as_str(), run.game_version.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ")}
                    }
                }
            }
            div { class: "run-header-actions",
                {
                    let filename = run.filename.clone();
                    let start_ms = run.start_ms;
                    rsx! {
                        button {
                            class: "btn btn-sm",
                            title: "Copy this run's card as an image, ready to paste into Discord",
                            onclick: move |_| {
                                let filename = filename.clone();
                                spawn(async move {
                                    match api::copy_run_summary(&filename, start_ms, "image").await {
                                        Ok(copied) if !copied.done => {}
                                        Ok(copied) => match copied.link {
                                            Some(link) => toast.show_with_copy("Card copied", link),
                                            None => toast.show("Card copied", ToastSeverity::Success),
                                        },
                                        Err(e) => toast.show(format!("Failed to copy card: {e}"), ToastSeverity::Normal),
                                    }
                                });
                            },
                            i { class: "fa-solid fa-share-nodes" }
                            " Share Run"
                        }
                    }
                }
                {
                    let (tags, note, save) = (run.tags.clone(), run.note.clone(), save_meta.clone());
                    rsx! {
                        button {
                            class: "btn btn-sm",
                            title: if hidden { "Show this run in Raid Summaries again" } else { "Hide this run from Raid Summaries; its pulls stay in the statistics" },
                            onclick: move |_| save(RunMeta { tags: tags.clone(), note: note.clone(), hidden: !hidden }),
                            i { class: if hidden { "fa-solid fa-eye" } else { "fa-solid fa-eye-slash" } }
                            if hidden { " Unhide" } else { " Hide Run" }
                        }
                    }
                }
                if let Some(path) = run.path.clone() {
                    button {
                        class: "btn btn-sm btn-primary",
                        title: "Open this log in Encounter Analysis",
                        disabled: opener.busy(),
                        onclick: move |_| opener.open_in_analysis(path.clone()),
                        i { class: "fa-solid fa-magnifying-glass-chart" }
                        " Open Log"
                    }
                } else if run.archived {
                    button {
                        class: "btn btn-sm btn-primary",
                        title: "This log is archived: restore it to the log directory, then open it in Encounter Analysis",
                        disabled: opener.busy(),
                        onclick: {
                            let filename = run.filename.clone();
                            move |_| opener.restore_and_open(filename.clone(), None)
                        },
                        i { class: "fa-solid fa-box-open" }
                        " Restore & Open"
                    }
                } else {
                    span { class: "pull-history-operation", title: "The log file was deleted; its pulls stay in the statistics",
                        i { class: "fa-solid fa-file-circle-xmark" }
                        " Log missing"
                    }
                }
            }
        }

        if hidden {
            div { class: "history-pick",
                i { class: "fa-solid fa-eye-slash" }
                " This run is hidden. It only shows while \"Show Hidden\" (More Filters) is on; its pulls still count in the statistics."
            }
        }
        if run.area_id == 0 {
            div { class: "history-pick",
                i { class: "fa-solid fa-triangle-exclamation" }
                " This log's history predates area ids, so boss order, clear status and the timed run are unknown. Re-scan it from the Logs tab."
            }
        }
        if run.instance_secs.is_none() && run.area_id != 0 {
            div { class: "history-pick",
                i { class: "fa-solid fa-rotate" }
                " This log's history predates trash fights and instance exits, so time in the instance and trash totals are unknown. Re-scan it from the Logs tab."
            }
        }
        div { class: "history-cards",
            // A flashpoint's clock starts on entry, so the Timer card already says this
            if let Some(secs) = run.instance_secs.filter(|_| !run.is_flashpoint) {
                div { class: "history-card", title: "From entering the instance to the final kill (or leaving, when not cleared)",
                    div { class: "k", i { class: "fa-solid fa-door-open" } " In Instance" }
                    div { class: "v", {fmt_secs(secs)} }
                    if let Some((text, class)) = &instance_delta {
                        div { class: "{class}", "{text}" }
                    } else {
                        div { class: "sub", if run.cleared { "entry to final kill" } else { "entry to exit" } }
                    }
                }
            }
            {
                let t = &run.timer;
                let achieved = t.achieved == Some(true);
                rsx! {
                    div {
                        class: if achieved { "history-card ok" } else { "history-card" },
                        title: if t.from_first_pull { "No start line crossing was logged; the clock runs from the first pull" } else { "Timed-run clock, from the timer start line" },
                        div { class: "k", i { class: "fa-solid fa-stopwatch" } " Timer" }
                        div { class: if achieved { "v ok" } else { "v" }, {fmt_secs(t.elapsed_secs)} }
                        div { class: "sub",
                            match t.limit_secs {
                                Some(l) if achieved => format!("under {}", fmt_secs(i64::from(l))),
                                Some(l) if run.kills < run.bosses_total => format!("{}/{} bosses · limit {}", run.kills, run.bosses_total, fmt_secs(i64::from(l))),
                                Some(l) => format!("over {}", fmt_secs(i64::from(l))),
                                None if run.cleared => "to the final kill".to_string(),
                                None => "to the last pull".to_string(),
                            }
                        }
                        if let Some((text, class)) = &timer_delta {
                            div { class: "{class}", "{text}" }
                        }
                    }
                }
            }
            div { class: "history-card", div { class: "k", "Boss Combat" }
                div { class: "v", {fmt_secs(run.pull_secs)} }
                div { class: "sub", if run.pulls == 1 { "1 pull" } else { "{run.pulls} pulls" } }
            }
            if run.instance_secs.is_some() {
                div { class: "history-card", div { class: "k", "Trash Combat" }
                    div { class: "v", {fmt_secs(trash_secs)} }
                    div { class: "sub", if d.trash.len() == 1 { "1 fight" } else { "{d.trash.len()} fights" } }
                }
                div { class: "history-card", title: "Out of combat while the timer ran: running, looting, breaks. Setting up before the timer starts doesn't count.",
                    div { class: "k", "Downtime" }
                    div { class: "v", {fmt_secs(downtime_secs)} }
                    if run.timer.elapsed_secs > 0 {
                        div { class: "sub", "{downtime_secs * 100 / run.timer.elapsed_secs} % of the timer" }
                    }
                }
            }
            div { class: "history-card", div { class: "k", "Bosses Killed" }
                div { class: if run.cleared { "v ok" } else { "v" },
                    if run.bosses_total > 0 { "{run.kills}/{run.bosses_total}" } else { "{run.kills}" }
                }
                div { class: "sub", if run.cleared { "Cleared" } else { "Not cleared" } }
            }
        }

        RunTimeline { detail: d.clone() }

        div { class: "run-tags",
            i { class: "fa-solid fa-tag", title: "Tags, e.g. your prog team" }
            for t in run.tags.iter() {
                {
                    let remove = {
                        let tags: Vec<String> = run.tags.iter().filter(|x| *x != t).cloned().collect();
                        let note = run.note.clone();
                        let save = save_meta.clone();
                        move |_| save(RunMeta { tags: tags.clone(), note: note.clone(), hidden })
                    };
                    rsx! {
                        span { class: "run-tag", "{t}"
                            button { title: "Remove tag", onclick: remove, i { class: "fa-solid fa-xmark" } }
                        }
                    }
                }
            }
            input {
                class: "run-tag-input",
                r#type: "text",
                list: "run-tag-options",
                placeholder: "Add tag…",
                value: "{tag_input}",
                oninput: move |e| tag_input.set(e.value()),
                onchange: {
                    let mut add = add_tag.clone();
                    move |e| add(e.value())
                },
                onkeydown: {
                    let mut add = add_tag.clone();
                    move |e| {
                        if e.key() == Key::Enter {
                            // Copy out first: `add` clears the signal, and a live read guard would panic
                            let value = tag_input.peek().clone();
                            add(value);
                        }
                    }
                },
            }
            datalist { id: "run-tag-options",
                for t in known_tags.iter().filter(|t| !run.tags.contains(*t)) {
                    option { value: "{t}" }
                }
            }
        }
        div { class: "run-note-row",
            input {
                class: "run-note",
                r#type: "text",
                maxlength: "140",
                placeholder: "One-line summary of this run (140 characters)",
                value: "{run.note}",
                onchange: {
                    let tags = run.tags.clone();
                    let save = save_meta.clone();
                    move |e| save(RunMeta { tags: tags.clone(), note: e.value().trim().chars().take(140).collect(), hidden })
                },
            }
            span { class: "run-note-count", "{run.note.chars().count()}/140" }
        }

        RunPlayers {
            players: d.players.clone(),
            me: run.character.clone(),
            has_trash: run.instance_secs.is_some(),
            combat_secs: run.pull_secs + trash_secs,
            european: eu,
        }

        // Bosses in order; each one opens onto its pulls
        div { class: "run-section",
            h4 { "Bosses" }
            div { class: "pull-history-table-wrap",
                table { class: "pull-history-table run-boss-table",
                    thead { tr { th { "" } th { "#" } th { "Boss" } th { "Pulls" } th { "Result" } th { "Deaths" } } }
                    tbody {
                        for (i, b) in d.bosses.iter().enumerate() {
                            {
                                let is_open = !b.skipped && open_bosses.read().contains(&b.name);
                                let toggle_name = b.name.clone();
                                let pulls: Vec<(usize, &PullRow)> = d.pulls.iter().enumerate().filter(|(_, p)| p.boss == b.name).collect();
                                rsx! {
                                    tr { key: "{b.name}",
                                        class: if b.skipped { "run-boss-row" } else if is_open { "run-boss-row expandable open" } else { "run-boss-row expandable" },
                                        onclick: move |_| {
                                            let mut set = open_bosses.write();
                                            if !set.remove(&toggle_name) {
                                                set.insert(toggle_name.clone());
                                            }
                                        },
                                        td { class: "run-boss-caret",
                                            if !b.skipped {
                                                i { class: if is_open { "fa-solid fa-chevron-down" } else { "fa-solid fa-chevron-right" } }
                                            }
                                        }
                                        td { "{i + 1}" }
                                        td { class: if b.skipped { "run-boss-skipped" } else { "run-boss-name" }, "{b.name}" }
                                        td { if b.skipped { "—" } else { "{b.pulls}" } }
                                        td {
                                            if b.killed {
                                                span { class: "pull-result kill", "Kill" }
                                                if let Some(s) = b.kill_secs { span { class: "sub", " at {fmt_secs(s)}" } }
                                            } else if b.skipped {
                                                span { class: "run-boss-skipped", "Not pulled" }
                                            } else {
                                                span { class: "pull-result wipe",
                                                    match b.best_hp_pct {
                                                        Some(p) => format!("Best {} %", fmt_pct(p)),
                                                        None => "No kill".to_string(),
                                                    }
                                                }
                                            }
                                        }
                                        td { if b.skipped { "—" } else { "{b.deaths}" } }
                                    }
                                    if is_open {
                                        tr { key: "{b.name}-pulls", class: "run-boss-pulls",
                                            td { colspan: "6",
                                                table { class: "pull-history-table run-pull-subtable",
                                                    thead { tr { th { "Time" } th { "Result" } th { "Duration" } th { "Deaths" } th { "First Death" } th { "" } } }
                                                    tbody {
                                                        for (idx, row) in pulls {
                                                            {
                                                                let (label, class) = result_badge(row, eu);
                                                                let encounter_id = row.encounter_id;
                                                                let path = row.path.clone();
                                                                let archived = row.archived.then(|| row.filename.clone());
                                                                let first = d.first_deaths.get(idx).cloned().flatten();
                                                                let first_rating = d.first_death_ratings.get(idx).copied().flatten();
                                                                rsx! {
                                                                    tr { key: "{row.encounter_id}",
                                                                        td { {short_ts(&row.timestamp)} }
                                                                        td { span { class: "{class}", "{label}" } }
                                                                        td { {formatting::format_duration(row.duration_seconds)} }
                                                                        td { "{row.deaths}" }
                                                                        td { class: "run-first-death",
                                                                            if let Some(name) = first {
                                                                                PlayerName { name, rating: first_rating }
                                                                            } else {
                                                                                "-"
                                                                            }
                                                                        }
                                                                        td {
                                                                            if let Some(path) = path {
                                                                                button {
                                                                                    class: "btn btn-xs btn-ghost",
                                                                                    title: "Open this pull in Encounter Analysis",
                                                                                    disabled: opener.busy(),
                                                                                    onclick: move |_| opener.open(path.clone(), Some(encounter_id)),
                                                                                    i { class: "fa-solid fa-magnifying-glass-chart" }
                                                                                }
                                                                            } else if let Some(filename) = archived {
                                                                                button {
                                                                                    class: "btn btn-xs btn-ghost",
                                                                                    title: "The log is archived: restore it, then open this pull in Encounter Analysis",
                                                                                    disabled: opener.busy(),
                                                                                    onclick: move |_| opener.restore_and_open(filename.clone(), Some(encounter_id)),
                                                                                    i { class: "fa-solid fa-box-open" }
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
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        DeathsByBoss { players: d.players.clone(), bosses: d.bosses.clone(), has_trash: run.instance_secs.is_some() }
    }
}
