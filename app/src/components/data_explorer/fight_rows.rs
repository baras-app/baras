use dioxus::prelude::*;

use crate::api;
use crate::components::encounter_types::FinishedFight;
use crate::components::overview_table::pct_tier;
use crate::components::use_parsely_upload;
use baras_types::history::iso_to_ms;
use baras_types::{TtkRating, formatting};

/// Consecutive pulls of one boss; trash and PvP fights stand alone
pub(super) fn boss_groups(fights: &[FinishedFight]) -> Vec<&[FinishedFight]> {
    fights
        .chunk_by(|a, b| a.boss_name.is_some() && a.boss_name == b.boss_name)
        .collect()
}

/// Arena rounds carry a tri-state outcome; everything else uses success
pub(super) fn result_icon(fight: &FinishedFight) -> Element {
    let (class, icon, title) = match fight.pvp_outcome.as_deref() {
        Some("win") => ("success", "fa-check", "Win"),
        Some("loss") => ("wipe", "fa-skull", "Loss"),
        Some(_) => ("unknown", "fa-question", "Outcome unknown"),
        None if fight.success => ("success", "fa-check", "Kill"),
        None => ("wipe", "fa-skull", "Wipe"),
    };
    rsx! {
        span { class: "result-indicator {class}", title, i { class: "fa-solid {icon}" } }
    }
}

/// A fight on its own has its name on a first line; pulls under a boss title are one line each
#[component]
pub(super) fn FightRow(
    fight: FinishedFight,
    selected: bool,
    in_group: bool,
    rating: Option<TtkRating>,
    on_select: EventHandler<u32>,
) -> Element {
    let mut parsely_upload = use_parsely_upload();
    let eu = crate::state::use_european();
    let fight_id = fight.fight_id;
    let is_pvp = fight.kind == "pvp";

    let pull_number = fight.name.rsplit_once(" - ").map_or("", |(_, n)| n);
    let name = match &fight.boss_name {
        Some(boss) if pull_number == "1" => boss,
        _ => &fight.name,
    };
    let length = formatting::format_duration(fight.duration_seconds);

    let since_entry = fight
        .instance_entered
        .as_deref()
        .and_then(iso_to_ms)
        .zip(fight.start.as_deref().and_then(iso_to_ms))
        .map(|(entered, start)| (start - entered) / 1000)
        .filter(|s| *s >= 0)
        .map(formatting::format_duration);
    let started = fight.start.as_deref().map(|iso| {
        let h12 = crate::display::clock_12h();
        let shown = match &since_entry {
            Some(since) if crate::display::start_since_entry() => format!("+{since}"),
            _ => crate::display::clock_iso(h12, iso, false),
        };
        let exact = crate::display::clock_iso(h12, iso, true);
        let title = match &since_entry {
            Some(since) => format!("Started {exact}, {since} after entering the instance"),
            None => format!("Started {exact}"),
        };
        (shown, title)
    });

    let npcs = fight
        .npc_names
        .iter()
        .map(String::as_str)
        .filter(|n| !n.trim().is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let row_title = [
        started.as_ref().map_or("", |(_, title)| title),
        if is_pvp { "" } else { &npcs },
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("\n");

    let boss_hp = fight
        .progress
        .as_ref()
        .filter(|_| !fight.success)
        .and_then(|p| p.single_boss_pct());

    rsx! {
        div {
            class: "sidebar-encounter-item fight-row",
            class: if selected { "selected" },
            title: "{row_title}",
            onclick: move |_| on_select.call(fight_id as u32),
            if !in_group {
                div { class: "fight-title",
                    {result_icon(&fight)}
                    span { class: "encounter-name", "{name}" }
                    span { class: "fight-length", "{length}" }
                }
            }
            div { class: "fight-line",
                if in_group {
                    {result_icon(&fight)}
                    span { class: "fight-number", "{pull_number}" }
                    span { class: "fight-length", "{length}" }
                }
                if fight.boss_name.is_some() || is_pvp || npcs.is_empty() {
                    if let Some((shown, _)) = &started {
                        span { class: "fight-start", "{shown}" }
                    }
                } else {
                    span { class: "fight-npcs", "{npcs}" }
                }
                if let Some(url) = fight.parsely_link.clone() {
                    button {
                        class: "parsely-upload-btn success",
                        title: "View on Parsely",
                        onclick: move |e| {
                            e.stop_propagation();
                            let url = url.clone();
                            spawn(async move { api::open_url(&url).await; });
                        },
                        i { class: "fa-solid fa-external-link" }
                    }
                } else {
                    button {
                        class: "parsely-upload-btn",
                        title: "Upload to Parsely",
                        onclick: {
                            let name = fight.name.clone();
                            let start_line = fight.event_start_line.unwrap_or(0);
                            let end_line = fight.event_end_line.unwrap_or(0);
                            let area_line = fight.area_entered_line;
                            move |e: MouseEvent| {
                                e.stop_propagation();
                                let name = name.clone();
                                spawn(async move {
                                    if let Some(path) = api::get_active_file().await {
                                        parsely_upload.open_encounter(path, name, fight_id, start_line, end_line, area_line);
                                    }
                                });
                            }
                        },
                        i { class: "fa-solid fa-cloud-arrow-up" }
                    }
                }
                if let Some(pct) = boss_hp {
                    span { class: "fight-boss-hp", title: "Lowest boss health", "{formatting::format_decimal(pct, 1, eu)}%" }
                }
                if let Some(r) = rating {
                    span {
                        class: "pct-badge {pct_tier(r.pct)}",
                        title: "{baras_types::percentile_label(r.pct)}\n~{r.source.total} total kills\n{r.source.updated_note()}",
                        "{r.pct}"
                    }
                }
            }
        }
    }
}
