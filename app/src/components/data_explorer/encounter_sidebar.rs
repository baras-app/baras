use dioxus::prelude::*;

use super::ctx::{ExplorerCtx, repaint_with};
use super::fight_rows::{FightRow, boss_groups, is_trash};
use crate::api;
use crate::components::encounter_types::area_lines;
use crate::components::toggle_switch::ToggleSwitch;
use crate::components::{ToastSeverity, use_parsely_upload, use_toast};
use crate::state::Feed;
use baras_types::formatting;

pub(super) fn encounter_sidebar(ctx: ExplorerCtx) -> Element {
    let ExplorerCtx {
        mut state,
        mut encounters,
        mut selected_encounter,
        auto_live,
        mut feed,
        is_live,
        show_only_bosses,
        mut collapsed_sections,
        mut sidebar_collapsed,
        filtered_history,
        sections,
        ttk_ratings,
        ..
    } = ctx;
    repaint_with(encounters);

    let mut toast = use_toast();
    let mut parsely_upload = use_parsely_upload();

    // Refetched when the log's encounters change or the backend writes a history file
    let mut history_version = use_signal(|| 0u32);
    api::use_tauri_event("history-updated", move |_| {
        let _ = history_version.try_write().map(|mut w| *w += 1);
    });
    let run_links = use_resource(move || {
        let (_, _) = (history_version(), encounters.read().len());
        async move { api::get_session_run_links().await }
    });
    let area_uploads = use_resource(move || {
        let (_, _) = ((parsely_upload.encounter_uploads)(), encounters.read().len());
        async move { api::get_area_uploads().await }
    });

    let mut select = move |id: u32| {
        feed.set(Feed::Pinned);
        selected_encounter.set(Some(id));
        spawn(api::show_fight_on_overlays(Some(id)));
    };

    rsx! {
        aside {
            class: if *sidebar_collapsed.read() { "explorer-sidebar collapsed" } else { "explorer-sidebar" },
            "data-hints": "",
            div { class: "sidebar-header",
                div { class: "sidebar-header-row",
                    if !*sidebar_collapsed.read() {
                        h3 {
                            i { class: "fa-solid fa-list" }
                            " Encounters"
                        }
                    }
                    button {
                        class: "sidebar-collapse-btn",
                        title: if *sidebar_collapsed.read() { "Expand encounters (S)" } else { "Collapse encounters (S)" },
                        "data-shortcut": "s",
                        onclick: move |_| { let v = *sidebar_collapsed.read(); sidebar_collapsed.set(!v); },
                        i { class: if *sidebar_collapsed.read() { "fa-solid fa-angles-right" } else { "fa-solid fa-angles-left" } }
                    }
                }
                if !*sidebar_collapsed.read() {
                    div { class: "history-controls",
                        ToggleSwitch {
                            label: "Bosses Only",
                            title: "Hide trash pulls and other non-boss fights",
                            class: "boss-filter-toggle",
                            checked: *show_only_bosses.read(),
                            on_change: move |checked: bool| {
                                crate::state::Config::save("settings", move |cfg| cfg.show_only_bosses = checked);
                            },
                        }
                        span { class: "encounter-count", title: "Encounters shown / total in this log",
                            "{filtered_history().len()}"
                            if *show_only_bosses.read() { " / {encounters().len()}" }
                        }
                    }
                }
            }

            if !*sidebar_collapsed.read() {
                div { class: "sidebar-live-button",
                    div {
                        class: if feed().is_following() { "sidebar-encounter-item selected live-query-item" } else { "sidebar-encounter-item live-query-item" },
                        onclick: move |_| {
                            if !is_live() {
                                feed.set(Feed::Following);
                            }
                            spawn(async move {
                                api::show_fight_on_overlays(None).await;
                                if let Some(info) = api::get_session_info().await {
                                    if info.in_combat {
                                        feed.set(Feed::Live);
                                        selected_encounter.set(None);
                                    } else if let Some(list) = api::get_encounter_history().await {
                                        let latest_id = list.last().map(|e| e.fight_id as u32);
                                        encounters.set(list);
                                        if let Some(id) = latest_id {
                                            selected_encounter.set(Some(id));
                                        }
                                    }
                                }
                            });
                        },
                        i { class: "fa-solid fa-play live-play-icon" }
                        span { class: "encounter-name",
                            if is_live() { " Live Encounter" } else { " Live" }
                        }
                        ToggleSwitch {
                            label: "auto",
                            title: "Switch to each new fight as it starts",
                            class: "live-query-toggle",
                            stop_propagation: true,
                            checked: *auto_live.read(),
                            on_change: move |checked: bool| {
                                if !checked {
                                    feed.set(Feed::Pinned);
                                } else if *feed.peek() == Feed::Pinned {
                                    feed.set(Feed::Following);
                                }
                                crate::state::Config::save("settings", move |cfg| cfg.data_explorer_auto_live = checked);
                            },
                        }
                    }
                }
                div { class: "sidebar-encounter-list",
                    if encounters().is_empty() {
                        div { class: "empty-state-guidance",
                            i { class: "fa-solid fa-inbox empty-state-icon" }
                            p { "No encounters" }
                            p { class: "hint", "Load a log file to see encounters" }
                        }
                    } else {
                        for (idx, (area_name, difficulty, area_encounters)) in sections().iter().enumerate() {
                            {
                                let section_key = format!("{}_{}", idx, area_name);
                                let is_collapsed = collapsed_sections().contains(&section_key);
                                let section_key_toggle = section_key.clone();
                                let chevron_class = if is_collapsed { "fa-chevron-right" } else { "fa-chevron-down" };
                                let run_link = run_links.read().as_ref().and_then(|links| {
                                    area_encounters
                                        .iter()
                                        .rev()
                                        .find_map(|e| links.iter().find(|l| l.encounter_id == e.fight_id))
                                        .cloned()
                                });

                                let instance_secs = crate::components::encounter_types::time_in_instance(area_encounters);
                                // Open world has neither: the count joins the name on one line
                                let one_line = difficulty.is_none() && instance_secs.is_none();

                                rsx! {
                                    div { class: "fight-area",
                                    div {
                                        class: "sidebar-section-header",
                                        onclick: move |_| {
                                            let mut set = collapsed_sections();
                                            if set.contains(&section_key_toggle) {
                                                set.remove(&section_key_toggle);
                                            } else {
                                                set.insert(section_key_toggle.clone());
                                            }
                                            collapsed_sections.set(set);
                                        },
                                        // Name on its own line so the meta and buttons never squeeze it
                                        div { class: "section-lines",
                                            div { class: "section-name",
                                                span { class: "section-area", "data-hint": "{area_name}", "{area_name}" }
                                                if one_line {
                                                    span { class: "section-count", " ({area_encounters.len()})" }
                                                }
                                                i { class: "fa-solid {chevron_class} collapse-icon" }
                                            }
                                            if !one_line {
                                            div { class: "section-meta",
                                                if let Some(diff) = difficulty {
                                                    span { class: "section-difficulty", "data-hint": "{diff}", "{baras_types::short_difficulty(&diff)} • " }
                                                }
                                                if let Some(secs) = instance_secs {
                                                    span { class: "section-difficulty", "data-hint": "Time in this instance",
                                                        i { class: "fa-regular fa-clock" }
                                                        " {formatting::format_duration(secs)}"
                                                    }
                                                }
                                                span { class: "section-count", " ({area_encounters.len()})" }
                                        if let Some(link) = run_link {
                                            div { class: "section-actions",
                                            button {
                                                class: "section-run-link",
                                                "data-hint": "Copy shareable card of this run",
                                                "aria-label": "Copy shareable card of this run",
                                                onclick: {
                                                    let (filename, start_ms) = (link.filename.clone(), link.start_ms);
                                                    move |e: MouseEvent| {
                                                        e.stop_propagation();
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
                                                    }
                                                },
                                                i { class: "fa-solid fa-share-nodes" }
                                            }
                                            button {
                                                class: "section-run-link",
                                                "data-tip": "run-link",
                                                "data-hint": "Open this run's raid summary",
                                                "aria-label": "Open this run's raid summary",
                                                onclick: {
                                                    let link = link.clone();
                                                    move |e: MouseEvent| {
                                                    e.stop_propagation();
                                                    let mut s = state.write();
                                                    s.history.selected_run = Some((link.filename.clone(), link.start_ms));
                                                    s.history.run_search.clear();
                                                    if link.is_flashpoint {
                                                        s.history.filter.flashpoints = true;
                                                    }
                                                    s.active_tab = crate::types::MainTab::RaidSummaries;
                                                    }
                                                },
                                                i { class: "fa-solid fa-dungeon" }
                                            }
                                            if let Some((start_line, end_line, area_line)) = area_lines(&encounters.read(), link.encounter_id) {
                                                if let Some(url) = area_uploads.read().iter().flatten().find(|a| (a.start_line, a.end_line) == (start_line, end_line)).map(|a| a.upload.link.clone()) {
                                                    button {
                                                        class: "section-run-link success",
                                                        "data-hint": "View area on Parsely",
                                                        "aria-label": "View area on Parsely",
                                                        onclick: move |e| {
                                                            e.stop_propagation();
                                                            let url = url.clone();
                                                            spawn(async move { api::open_url(&url).await; });
                                                        },
                                                        i { class: "fa-solid fa-external-link" }
                                                    }
                                                } else {
                                                    button {
                                                        class: "section-run-link",
                                                        "data-hint": "Upload area to Parsely",
                                                        "aria-label": "Upload area to Parsely",
                                                        onclick: {
                                                            let name = area_name.clone();
                                                            move |e: MouseEvent| {
                                                                e.stop_propagation();
                                                                let name = name.clone();
                                                                spawn(async move {
                                                                    if let Some(path) = api::get_active_file().await {
                                                                        parsely_upload.open_encounter(path, name, None, start_line, end_line, area_line);
                                                                    }
                                                                });
                                                            }
                                                        },
                                                        i { class: "fa-solid fa-cloud-arrow-up" }
                                                    }
                                                }
                                            }
                                            }
                                        }
                                            }
                                            }
                                        }
                                    }

                                    if !is_collapsed {
                                        for group in boss_groups(area_encounters) {
                                            div { key: "{group[0].fight_id}", class: "fight-group", class: if is_trash(&group[0]) { "fight-group-trash" },
                                                if group.len() > 1 {
                                                    div {
                                                        class: "fight-boss",
                                                        "data-hint": "Show the latest pull",
                                                        onclick: {
                                                            let latest = group[0].fight_id as u32;
                                                            move |_| select(latest)
                                                        },
                                                        span { class: "encounter-name", {group[0].boss_name.as_deref().unwrap_or_default()} }
                                                        span { class: "fight-pulls", "{group.len()} pulls" }
                                                    }
                                                }
                                                for fight in group {
                                                    FightRow {
                                                        key: "{fight.fight_id}",
                                                        fight: fight.clone(),
                                                        selected: *selected_encounter.read() == Some(fight.fight_id as u32),
                                                        rating: ttk_ratings.read().get(&fight.fight_id).cloned(),
                                                        in_group: group.len() > 1,
                                                        on_select: select,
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
