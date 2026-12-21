mod conquest;
mod editor;
mod filter;
mod lockouts;
mod matrix;
mod table;
mod timers;

use crate::components::multi_select::{Entry, MultiSelect, class_entries, discipline_entries, plain_entries};
use crate::components::toggle_switch::ToggleSwitch;
use baras_types::history::{PullFilter, keeps};
use dioxus::prelude::*;

use baras_types::characters::{CharacterRecord, CharacterRow};

use crate::api;
use crate::components::sort::use_sort;
use crate::components::{ToastSeverity, use_toast};
use crate::state::{shown_tiers, use_config};
use crate::types::{MainTab, Ui};

use conquest::ConquestTable;
use editor::{CharacterEditor, EditTarget};
use filter::{LockFilter, lock_filter_block};
use lockouts::until;
use matrix::{LockoutMatrix, TierPicks};
use table::{CharacterTable, SortKey, sort_rows};
use timers::TimerMatrix;

#[derive(Clone, Copy, PartialEq)]
enum View {
    Roster,
    Lockouts,
    Timers,
    Conquest,
}

/// Each empty list means "any"
#[derive(Clone, PartialEq, Default)]
struct RosterFilter {
    servers: Vec<String>,
    roles: Vec<String>,
    factions: Vec<String>,
    classes: Vec<String>,
    geared: Vec<String>,
}

impl RosterFilter {
    fn keeps(&self, row: &CharacterRow) -> bool {
        keeps(&self.servers, &row.server)
            && keeps(&self.factions, row.faction.label())
            && keeps_any(&self.roles, row.geared_roles.iter().map(String::as_str))
            && keeps_any(&self.classes, row.classes.iter().map(|c| c.name.as_str()))
            && keeps_any(
                &self.geared,
                row.disciplines
                    .iter()
                    .flatten()
                    .filter(|d| row.geared.contains(&d.name))
                    .map(|d| d.name.as_str()),
            )
    }
}

fn keeps_any<'a>(picked: &[String], mut values: impl Iterator<Item = &'a str>) -> bool {
    picked.is_empty() || values.any(|v| keeps(picked, v))
}

fn entries(pairs: &[(&str, &str)]) -> Vec<Entry> {
    pairs
        .iter()
        .map(|(v, l)| (l.to_string(), vec![v.to_string()]))
        .collect()
}

fn matches(row: &CharacterRow, search: &str, filter: &RosterFilter) -> bool {
    let q = search.trim().to_lowercase();
    let text = || {
        [&row.name, &row.guild, &row.note, &row.server]
            .into_iter()
            .any(|f| f.to_lowercase().contains(&q))
    };
    (q.is_empty() || text()) && filter.keeps(row)
}

#[component]
pub fn CharactersPanel(state: Ui) -> Element {
    let mut toast = use_toast();
    let mut roster = use_resource(|| async move { api::get_character_roster().await.unwrap_or_default() });
    let mut search = use_signal(String::new);
    let mut filter: Signal<RosterFilter> = use_signal(RosterFilter::default);
    let mut show_hidden = use_signal(|| false);
    let mut view = use_signal(|| View::Roster);
    let config = use_config().value;
    let matrix_tiers = use_memo(move || shown_tiers(config.read().lockout_tiers));
    let locked_for: Signal<LockFilter> = use_signal(LockFilter::default);
    let sort = use_sort(SortKey::LastSeen, true);
    let mut editing: Signal<Option<EditTarget>> = use_signal(|| None);

    // A pull just landed: lockouts may have changed
    let mut pulls = use_signal(|| 0u32);
    api::use_tauri_event("history-updated", move |_| {
        let _ = pulls.try_write().map(|mut w| *w += 1);
    });
    use_effect(move || {
        if *pulls.read() > 0 {
            roster.restart();
        }
    });

    let data = roster.read().clone().unwrap_or_default();
    let hidden_count = data.rows.iter().filter(|r| r.hidden).count();
    // Everything the toolbar keeps; the lockout counts are over these
    let pool: Vec<&CharacterRow> = data
        .rows
        .iter()
        .filter(|r| r.hidden == *show_hidden.read())
        .filter(|r| matches(r, &search.read(), &filter.read()))
        .collect();
    let mut rows: Vec<CharacterRow> = pool
        .iter()
        .filter(|r| locked_for.read().keeps(r))
        .map(|r| (*r).clone())
        .collect();
    sort_rows(&mut rows, sort);
    let total = data.rows.len() - hidden_count;
    let conquest_done = rows.iter().filter(|r| r.conquest_done).count();
    let f = filter.read().clone();
    let reload = move |_| roster.restart();
    let on_delete = move |row: CharacterRow| {
        spawn(async move {
            match api::delete_character(&row.key).await {
                Ok(true) => {
                    toast.show(
                        format!("Removed {}. Tick “Hidden” to bring it back.", row.name),
                        ToastSeverity::Success,
                    );
                    roster.restart();
                }
                _ => toast.show("Could not remove the character", ToastSeverity::Normal),
            }
        });
    };
    let on_restore = move |row: CharacterRow| {
        spawn(async move {
            if api::restore_character(&row.key).await.is_ok() {
                roster.restart();
            }
        });
    };

    let on_toggle = move |(key, name): (String, String)| {
        spawn(async move {
            match api::toggle_geared(&key, &name).await {
                Ok(true) => roster.restart(),
                _ => toast.show("Failed to save the character", ToastSeverity::Normal),
            }
        });
    };

    let on_conquest = move |key: String| {
        spawn(async move {
            match api::toggle_conquest(&key).await {
                Ok(true) => roster.restart(),
                _ => toast.show("Failed to save the character", ToastSeverity::Normal),
            }
        });
    };

    // The other filters start clean
    let on_history = move |row: CharacterRow| {
        let mut state = state;
        let mut s = state.write();
        let old = std::mem::take(&mut s.history.filter);
        s.history.filter = PullFilter {
            characters: vec![row.name],
            servers: Some(row.server).filter(|v| !v.is_empty()).into_iter().collect(),
            flashpoints: old.flashpoints,
            min_pull_secs: old.min_pull_secs,
            live_patch: old.live_patch,
            ..Default::default()
        };
        s.active_tab = MainTab::BossStats;
    };

    rsx! {
        div { class: "history-panel characters-panel",
            div { class: "history-toolbar",
                input {
                    class: "search-input characters-search",
                    r#type: "text",
                    placeholder: "Search name, guild, note…",
                    value: "{search}",
                    oninput: move |e| search.set(e.value()),
                }
                MultiSelect {
                    any_label: "All Servers",
                    noun: "servers",
                    entries: plain_entries(&data.servers),
                    picked: f.servers.clone(),
                    on_change: move |v| filter.write().servers = v,
                }
                MultiSelect {
                    any_label: "Any Class",
                    noun: "classes",
                    title: "Mirror classes count as one",
                    entries: class_entries(data.rows.iter().flat_map(|r| r.classes.iter().map(|c| c.name.as_str()))),
                    picked: f.classes.clone(),
                    on_change: move |v| filter.write().classes = v,
                }
                MultiSelect {
                    any_label: "Any Geared Discipline",
                    noun: "disciplines",
                    title: "Characters geared for it; mirror disciplines count as one",
                    entries: discipline_entries(
                        &data.rows.iter().flat_map(|r| r.disciplines.iter().flatten().map(|d| d.name.clone())).collect::<Vec<_>>(),
                    ),
                    picked: f.geared.clone(),
                    on_change: move |v| filter.write().geared = v,
                }
                MultiSelect {
                    any_label: "Any Geared Role",
                    noun: "roles",
                    entries: entries(&[("Tank", "Tank"), ("Healer", "Healer"), ("Dps", "DPS")]),
                    picked: f.roles.clone(),
                    on_change: move |v| filter.write().roles = v,
                }
                MultiSelect {
                    any_label: "Both Factions",
                    noun: "factions",
                    entries: entries(&[("Republic", "Republic"), ("Empire", "Empire")]),
                    picked: f.factions.clone(),
                    on_change: move |v| filter.write().factions = v,
                }
                if hidden_count > 0 {
                    ToggleSwitch {
                        label: format!("Hidden ({hidden_count})"),
                        title: "Show the characters you removed instead",
                        checked: *show_hidden.read(),
                        on_change: move |v| show_hidden.set(v),
                    }
                }
                button {
                    class: "btn btn-xs characters-add",
                    onclick: move |_| editing.set(Some(EditTarget { record: CharacterRecord::default(), previous_key: None, lockouts: Vec::new(), timers: Vec::new(), classes: Vec::new() })),
                    i { class: "fa-solid fa-plus" }
                    " Add Character"
                }
            }
            div { class: "characters-summary",
                div { class: "history-cards characters-stats",
                    div { class: "history-card",
                        div { class: "k", "Characters" }
                        div { class: "v", "{total}" }
                    }
                    div { class: "history-card", title: "Veteran and Master lockouts clear on Tuesday at the reset hour",
                        div { class: "k", "Weekly Reset" }
                        div { class: "v small", {until(data.next_weekly_reset_ms)} }
                    }
                    div { class: "history-card", title: "Story lockouts clear every day at the reset hour",
                        div { class: "k", "Daily Reset" }
                        div { class: "v small", {until(data.next_daily_reset_ms)} }
                    }
                    if *view.read() == View::Conquest {
                        div { class: "history-card", title: "Characters shown with conquest done this week",
                            div { class: "k", "Conquest" }
                            div { class: "v", "{conquest_done} / {rows.len()}" }
                        }
                    }
                }
                {lock_filter_block(&data.operations, &pool, locked_for)}
            }
            div { class: "data-tab-selector characters-views",
                for (v, icon, label, title) in [
                    (View::Roster, "fa-table-list", "Roster", "Every character with its details"),
                    (View::Lockouts, "fa-table-cells", "Lockouts", "Who is locked out of what, boss by boss"),
                    (View::Timers, "fa-stopwatch", "Timers", "Timed runs cleared per operation, for the timer titles"),
                    (View::Conquest, "fa-flag-checkered", "Conquest", "Weekly conquest goal per character, ticked by hand"),
                ] {
                    button { class: if *view.read() == v { "data-tab active" } else { "data-tab" }, title, onclick: move |_| view.set(v),
                        i { class: "fa-solid {icon}" } " {label}"
                    }
                }
                if *view.read() == View::Lockouts {
                    TierPicks { tiers: matrix_tiers() }
                }
            }
            match *view.read() {
                View::Lockouts => rsx! {
                    LockoutMatrix {
                        rows,
                        operations: data.operations.clone(),
                        tiers: matrix_tiers(),
                        on_edit: move |row: CharacterRow| editing.set(Some(EditTarget::from(&row))),
                    }
                },
                View::Timers => rsx! {
                    TimerMatrix {
                        rows,
                        operations: data.timer_operations.clone(),
                        on_edit: move |row: CharacterRow| editing.set(Some(EditTarget::from(&row))),
                    }
                },
                View::Conquest => rsx! {
                    ConquestTable {
                        rows,
                        on_edit: move |row: CharacterRow| editing.set(Some(EditTarget::from(&row))),
                        on_toggle: on_conquest,
                    }
                },
                View::Roster => rsx! {
                    CharacterTable {
                        rows,
                        sort,
                        on_edit: move |row: CharacterRow| editing.set(Some(EditTarget::from(&row))),
                        on_delete,
                        on_restore,
                        on_toggle,
                        on_history,
                    }
                },
            }
            if let Some(target) = editing.read().clone() {
                CharacterEditor {
                    target,
                    servers: data.servers.clone(),
                    guilds: data.rows.iter().map(|r| r.guild.clone()).filter(|g| !g.is_empty()).collect::<std::collections::BTreeSet<_>>().into_iter().collect(),
                    operations: data.operations.clone(),
                    timer_operations: data.timer_operations.clone(),
                    class_disciplines: data.class_disciplines.clone(),
                    on_close: move |_| editing.set(None),
                    on_saved: reload,
                }
            }
        }
    }
}
