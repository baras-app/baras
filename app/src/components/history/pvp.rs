//! PvP Statistics: warzones and arenas kept apart, each with its record and
//! win rate over time (arenas only: two round wins take the match; warzone
//! outcomes are not in the log), personal bests, scoreboard trends, and
//! boards for maps, your disciplines, and the people you play with and
//! against. One fetch of compact match rows; everything here is derived
//! from them locally. The filtered list is computed once per change and
//! shared with the child views as a signal, not copied into each.

use dioxus::prelude::*;

use baras_types::history::{BackfillEvent, PvpMatchRow, keeps, live_patches};

use super::Backfill;
use super::heatmap::MONTHS;
use super::pvp_bests::PvpBests;
use super::pvp_boards::{Board, keyed, killing_blows, names, rate_people, tally, versus_disciplines, win_rate};
use super::pvp_person::{HeadToHead, PersonSearch};
use super::pvp_table::PvpTable;
use super::pvp_trends::PvpTrends;
use super::pvp_winrate::WinRateChart;
use super::scroll::use_paged;
use super::toolbar::PatchSelect;
use crate::api;
use crate::components::multi_select::{MultiSelect, discipline_entries, plain_entries, toggle_value};
use crate::components::toggle_switch::ToggleSwitch;
use crate::components::{ToastSeverity, use_toast};
use crate::types::UiSessionState;

/// Rows shown on the people boards
const PEOPLE: usize = 12;

/// Local filters within the chosen mode. Empty = any.
#[derive(Clone, PartialEq, Default)]
struct PvpFilter {
    characters: Vec<String>,
    maps: Vec<String>,
    /// Discipline names to keep (mirror pairs together); empty = any
    disciplines: Vec<String>,
    servers: Vec<String>,
    versions: Vec<String>,
    /// `YYYY-MM` months to keep; empty = any time
    months: Vec<String>,
    /// Only matches this player was in, on either side
    person: String,
}

impl PvpFilter {
    fn matches(&self, r: &PvpMatchRow) -> bool {
        keeps(&self.characters, &r.character)
            && keeps(&self.maps, &r.map)
            && (self.disciplines.is_empty() || r.discipline.as_ref().is_some_and(|d| self.disciplines.contains(d)))
            && keeps(&self.servers, &r.server)
            && keeps(&self.versions, &r.game_version)
            && (self.months.is_empty() || r.timestamp.get(..7).is_some_and(|m| self.months.iter().any(|x| x == m)))
            && (self.person.is_empty() || r.players.iter().any(|p| p.name == self.person))
    }

    fn active(&self) -> usize {
        [
            &self.characters,
            &self.maps,
            &self.disciplines,
            &self.servers,
            &self.versions,
            &self.months,
        ]
        .iter()
        .filter(|v| !v.is_empty())
        .count()
            + usize::from(!self.person.is_empty())
    }
}

/// Months with matches, newest first: ("Nov 2026", ["2026-11"])
fn month_entries(rows: &[&PvpMatchRow]) -> Vec<(String, Vec<String>)> {
    let mut months = distinct(rows.iter().filter_map(|r| r.timestamp.get(..7)));
    months.reverse();
    months
        .into_iter()
        .map(|ym| {
            let name = ym
                .get(5..7)
                .and_then(|m| m.parse::<usize>().ok())
                .and_then(|m| MONTHS.get(m.wrapping_sub(1)))
                .copied()
                .unwrap_or("?");
            (format!("{name} {}", &ym[..4]), vec![ym])
        })
        .collect()
}

fn distinct<'a>(it: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut v: Vec<String> = it.filter(|s| !s.is_empty()).map(str::to_string).collect();
    v.sort();
    v.dedup();
    v
}

#[component]
pub fn PvpTab(european: bool, backfill: Backfill, state: Signal<UiSessionState>) -> Element {
    let mut toast = use_toast();
    let mut state = state;
    let mut arena = use_signal(|| true);
    let mut filter = use_signal(PvpFilter::default);
    let paged = use_paged("pvp");
    let mut show_hidden = use_signal(|| false);

    let mut matches = use_resource(|| async move { api::get_pvp_matches().await.unwrap_or_default() });
    // A live match just ended, or a re-scan finished
    use_effect(move || {
        if matches!(*backfill.event.read(), Some(BackfillEvent::Done { .. })) || *backfill.history.read() > 0 {
            matches.restart();
        }
    });

    // Every match the filters keep, hidden ones too (the table lists those on request)
    let filtered = use_memo(move || {
        let is_arena = arena();
        let history = &state.read().history;
        // An arena is whole once either side has its two rounds; warzones have no such signal
        let full_only = is_arena && history.pvp_full_only;
        // Arena matches are short by nature; the floor is for warzones the game cut short
        let min_secs = if is_arena { 0 } else { i64::from(history.pvp_min_secs) };
        let mut f = filter.read().clone();
        let all = matches.read();
        // No patch picked: the live one, unless the setting is off
        if history.filter.live_patch && f.versions.is_empty() {
            f.versions = live_patches(all.iter().flatten().map(|r| r.game_version.as_str()));
        }
        all.iter()
            .flatten()
            .filter(|r| {
                r.arena == is_arena && (!full_only || r.won.is_some()) && r.duration_seconds >= min_secs && f.matches(r)
            })
            .cloned()
            .collect::<Vec<PvpMatchRow>>()
    });
    // What every number counts: hidden matches never do
    let rows = use_memo(move || {
        filtered
            .read()
            .iter()
            .filter(|r| !r.hidden)
            .cloned()
            .collect::<Vec<_>>()
    });
    // Name suggestions for the player search: everyone seen in this mode
    let people = use_memo(move || {
        let is_arena = arena();
        distinct(
            matches
                .read()
                .iter()
                .flatten()
                .filter(|r| r.arena == is_arena)
                .flat_map(|r| r.players.iter().map(|p| p.name.as_str())),
        )
    });

    let all_read = matches.read();
    let all: &[PvpMatchRow] = all_read.as_deref().unwrap_or_default();
    let loaded = all_read.is_some();
    let is_arena = arena();
    let f = filter.read().clone();
    let history = state.read().history.clone();
    let full_only = is_arena && history.pvp_full_only;
    let min_secs = history.pvp_min_secs;
    // The mode scopes everything, filters narrow within it
    let pool: Vec<&PvpMatchRow> = all.iter().filter(|r| r.arena == is_arena).collect();
    let characters = distinct(pool.iter().map(|r| r.character.as_str()));
    let maps = distinct(pool.iter().map(|r| r.map.as_str()));
    let disciplines = distinct(pool.iter().filter_map(|r| r.discipline.as_deref()));
    let servers = distinct(pool.iter().map(|r| r.server.as_str()));
    let versions = distinct(pool.iter().map(|r| r.game_version.as_str()));
    let (wz_count, arena_count) = all
        .iter()
        .fold((0, 0), |(w, a), r| if r.arena { (w, a + 1) } else { (w + 1, a) });

    let counted = rows.read();
    let total = counted.len();
    let wins = counted.iter().filter(|r| r.won == Some(true)).count() as u32;
    let losses = counted.iter().filter(|r| r.won == Some(false)).count() as u32;
    let record_rate = win_rate(wins, losses)
        .map(|p| format!("{p} %"))
        .unwrap_or_else(|| "—".into());
    let map_board = tally(&counted, |r| vec![(r.map.as_str(), None)]);
    let disc_board = tally(&counted, |r| {
        r.discipline
            .as_deref()
            .map(|d| (d, r.discipline_icon.as_deref()))
            .into_iter()
            .collect()
    });
    let blows = killing_blows(&counted);
    let versus = if is_arena {
        versus_disciplines(&counted)
    } else {
        Vec::new()
    };
    let mut mates = tally(&counted, |r| keyed(names(r, true)));
    let mut foes = tally(&counted, |r| keyed(names(r, false)));
    mates.truncate(PEOPLE);
    foes.truncate(PEOPLE);
    rate_people(&mut mates, &counted);
    rate_people(&mut foes, &counted);
    drop(counted);

    let mut set = move |apply: fn(&mut PvpFilter, String), v: String| {
        apply(&mut filter.write(), v);
        paged.show_all("");
    };
    // Multi-select change (toolbar list or board click); starts the table over
    let mut pick = move |field: fn(&mut PvpFilter) -> &mut Vec<String>, v: Vec<String>| {
        *field(&mut filter.write()) = v;
        paged.show_all("");
    };
    // Board clicks toggle one value; a discipline brings its mirror, as in the list
    // Compute in its own statement: a `filter.read()` temporary inside the call
    // arguments would outlive into `pick`'s `filter.write()` and panic
    let pick_map = move |name: String| {
        let v = toggle_value(&filter.read().maps, &name, false);
        pick(|f| &mut f.maps, v);
    };
    let pick_disc = move |name: String| {
        let v = toggle_value(&filter.read().disciplines, &name, true);
        pick(|f| &mut f.disciplines, v);
    };
    let pick_person = move |name: String| {
        let v = if filter.read().person == name {
            String::new()
        } else {
            name
        };
        set(|f, v| f.person = v, v);
    };

    rsx! {
        div { class: "pull-history-main pvp-main",
            // Navigation: the mode switch and the match count
            div { class: "pvp-head",
                div { class: "data-tab-selector pvp-views",
                    button { class: if !is_arena { "data-tab active" } else { "data-tab" }, title: "8-player warzone matches",
                        onclick: move |_| { arena.set(false); filter.set(PvpFilter::default()); },
                        i { class: "fa-solid fa-flag" } " Warzones " span { class: "section-count", "{wz_count}" }
                    }
                    button { class: if is_arena { "data-tab active" } else { "data-tab" }, title: "4-player arena matches, best of three rounds",
                        onclick: move |_| { arena.set(true); filter.set(PvpFilter::default()); },
                        i { class: "fa-solid fa-khanda" } " Arenas " span { class: "section-count", "{arena_count}" }
                    }
                }
                span { class: "pull-history-count", "{total} of {pool.len()} matches" }
            }
            // Filters get their own bar, wrapping within it
            div { class: "history-toolbar pvp-filters",
                MultiSelect {
                    any_label: "All Characters",
                    noun: "characters",
                    entries: plain_entries(&characters),
                    picked: f.characters.clone(),
                    on_change: move |v| pick(|f| &mut f.characters, v),
                }
                MultiSelect {
                    any_label: "Any Map",
                    noun: "maps",
                    entries: plain_entries(&maps),
                    picked: f.maps.clone(),
                    on_change: move |v| pick(|f| &mut f.maps, v),
                }
                MultiSelect {
                    any_label: "Any Discipline",
                    noun: "disciplines",
                    title: "Mirror disciplines count as one",
                    entries: discipline_entries(&disciplines),
                    picked: f.disciplines.clone(),
                    on_change: move |v| pick(|f| &mut f.disciplines, v),
                }
                if servers.len() > 1 || !f.servers.is_empty() {
                    MultiSelect {
                        any_label: "Any Server",
                        noun: "servers",
                        entries: plain_entries(&servers),
                        picked: f.servers.clone(),
                        on_change: move |v| pick(|f| &mut f.servers, v),
                    }
                }
                PatchSelect {
                    versions: versions.clone(),
                    picked: f.versions.clone(),
                    live: history.filter.live_patch,
                    on_change: move |v| pick(|f| &mut f.versions, v),
                }
                MultiSelect {
                    any_label: "Any Time",
                    noun: "months",
                    title: "Only matches in these months",
                    entries: month_entries(&pool),
                    picked: f.months.clone(),
                    on_change: move |v| pick(|f| &mut f.months, v),
                }
                PersonSearch { names: people, on_pick: move |name: String| set(|f, v| f.person = v, name) }
                if !f.person.is_empty() {
                    span { class: "library-day-pick", title: "Only matches with this player on either side",
                        i { class: "fa-solid fa-user" } " {f.person}"
                        button { class: "btn btn-xs btn-ghost", title: "Every player again", onclick: move |_| set(|f, v| f.person = v, String::new()), i { class: "fa-solid fa-xmark" } }
                    }
                }
                if is_arena {
                    ToggleSwitch {
                        label: "Full Matches Only",
                        title: "Hide arenas neither side won two rounds of (timeouts, a quit); remembered across restarts",
                        class: "history-switch",
                        checked: full_only,
                        on_change: move |checked: bool| {
                            state.write().history.pvp_full_only = checked;
                            paged.show_all("");
                            spawn(async move {
                                if let Err(err) = api::patch_config(|cfg| cfg.pvp_full_matches_only = checked).await {
                                    toast.show(format!("Failed to save settings: {err}"), ToastSeverity::Normal);
                                }
                            });
                        },
                    }
                } else {
                    label { class: "history-min-secs", title: "Leave out short warzones, such as ones the game ended early (0 = keep all); remembered across restarts",
                        "Ignore Matches Under"
                        input {
                            r#type: "number",
                            class: "pull-history-date",
                            min: "0",
                            step: "30",
                            value: "{min_secs}",
                            onchange: move |e| {
                                let secs = e.value().trim().parse::<u32>().unwrap_or(0);
                                state.write().history.pvp_min_secs = secs;
                                paged.show_all("");
                                spawn(async move {
                                    if let Err(err) = api::patch_config(|cfg| cfg.pvp_min_match_secs = secs).await {
                                        toast.show(format!("Failed to save settings: {err}"), ToastSeverity::Normal);
                                    }
                                });
                            },
                        }
                        "s"
                    }
                }
                ToggleSwitch {
                    label: "Show Hidden",
                    title: "List the matches you hid (dimmed); they stay out of the numbers",
                    class: "history-switch",
                    checked: show_hidden(),
                    on_change: move |checked: bool| show_hidden.set(checked),
                }
                button {
                    class: if f.active() > 0 { "btn btn-xs history-clear active" } else { "btn btn-xs history-clear" },
                    disabled: f.active() == 0,
                    title: "Clear filters (X)",
                    "data-shortcut": "x",
                    onclick: move |_| filter.set(PvpFilter::default()),
                    i { class: "fa-solid fa-filter-circle-xmark" } " Clear Filters"
                }
            }

            if loaded && all.is_empty() {
                div { class: "pvp-empty",
                    i { class: "fa-solid fa-crosshairs" }
                    p { "No PvP matches recorded yet." }
                    p { class: "hint", "Warzones and arenas are picked up from your logs the same way boss pulls are. Logs scanned before this view existed need one re-scan." }
                    button { class: "btn btn-sm", disabled: backfill.running(), onclick: move |_| backfill.start(true),
                        i { class: "fa-solid fa-rotate" } " Scan Logs"
                    }
                }
            } else {
                // Arenas lead with the record beside the win rate over time;
                // warzones have no result, so their match count opens the bests row
                if is_arena {
                    div { class: "pvp-top",
                        div { class: "history-cards pvp-stats",
                            div { class: "history-card", div { class: "k", "Matches" } div { class: "v", "{total}" } }
                            div { class: "history-card", title: "Two round wins take the match; matches the rounds did not decide count for neither side",
                                div { class: "k", "Record" }
                                div { class: "v", "{wins}–{losses}" }
                            }
                            div { class: if wins >= losses { "history-card good" } else { "history-card bad" }, title: "Wins over decided matches",
                                div { class: "k", "Win Rate" }
                                div { class: "v", "{record_rate}" }
                            }
                        }
                        WinRateChart { rows }
                    }
                    PvpBests { rows, european }
                } else {
                    PvpBests { rows, european,
                        div { class: "history-card", div { class: "k", "Matches" } div { class: "v", "{total}" } }
                    }
                }
                PvpTrends { rows, european }

                div { class: "pvp-boards",
                    Board { title: "Maps", icon: "fa-solid fa-map", rows: map_board, record: is_arena, active: f.maps.clone(), on_pick: pick_map }
                    Board { title: "Your disciplines", icon: "fa-solid fa-user-shield", rows: disc_board, record: is_arena, active: f.disciplines.clone(), on_pick: pick_disc }
                    Board { title: "Played with most", icon: "fa-solid fa-people-group", rows: mates, record: is_arena, active: vec![f.person.clone()], on_pick: pick_person }
                    Board { title: "Played against most", icon: "fa-solid fa-skull-crossbones", rows: foes, record: is_arena, active: vec![f.person.clone()], on_pick: pick_person }
                    Board { title: "Kills–Deaths vs Opponents", icon: "fa-solid fa-crosshairs", rows: blows, record: true, kd: true, active: vec![f.person.clone()], on_pick: pick_person }
                    if is_arena {
                        Board { title: "Versus Disciplines", icon: "fa-solid fa-shield-halved", rows: versus, record: true }
                    }
                }

                if !f.person.is_empty() {
                    HeadToHead { person: f.person.clone(), rows, arena: is_arena }
                }

                PvpTable { filtered, arena: is_arena, show_hidden: show_hidden(), european, paged, on_hidden: move |_| matches.restart() }
            }
        }
    }
}
