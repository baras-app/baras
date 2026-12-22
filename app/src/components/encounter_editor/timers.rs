use dioxus::prelude::*;

use crate::api;
use crate::components::def_list::{ColSort, HideDisabled, ListCount, ListHead, name_sort, sort_by_column};
use crate::components::editor_common::{ENCOUNTER_ORIGIN, Origin, OriginFilter, origin_counts};
use crate::components::editor_drawer::use_drawer_guard;
use crate::components::effect_editor::slug_id;
use crate::components::toast::{ToastSeverity, use_toast};
use crate::types::{
    AlertTrigger, AudioConfig, BossTimerDefinition, BossWithPath, EncounterItem, TimerDisplayTarget, Trigger,
};

use super::InlineNameCreator;
use super::boss_header::set_sounds;
use super::item_clipboard::PasteItemButton;
use super::log_limits::LogLimitsHelp;
use super::tabs::EncounterData;
use super::timer_row::{self, TimerRow};

// ─────────────────────────────────────────────────────────────────────────────
// Timers Tab
// ─────────────────────────────────────────────────────────────────────────────

fn default_timer(name: String) -> BossTimerDefinition {
    BossTimerDefinition {
        id: String::new(),
        name,
        display_text: None,
        note: None,
        trigger: Trigger::CombatStart,
        duration_secs: 30.0,
        is_alert: false,
        alert_on: AlertTrigger::default(),
        alert_text: None,
        alert_countdown_secs: None,
        color: [255, 128, 0, 255],
        icon_ability_id: None,
        conditions: vec![],
        phases: vec![],
        counter_condition: None,
        difficulties: vec!["story".to_string(), "veteran".to_string(), "master".to_string()],
        group_size: None,
        enabled: true,
        can_be_refreshed: false,
        per_target: false,
        per_source: false,
        retrigger_lockout_secs: None,
        repeats: 0,
        chains_to: None,
        cancel_trigger: None,
        alert_at_secs: None,
        show_on_raid_frames: false,
        show_at_secs: 0.0,
        display_targets: vec![TimerDisplayTarget::TimersA],
        focus: Default::default(),
        audio: AudioConfig::default(),
        roles: vec!["Tank".into(), "Healer".into(), "Dps".into()],
        wait_for_ability: Vec::new(),
        hold_on_near_tie: false,
        window_gcds: None,
        moves_timer: Vec::new(),
    }
}

const DRAFT_TIMER_ID: &str = "__new_draft__";

static TIMER_SORT: GlobalSignal<ColSort> = Signal::global(|| name_sort(&timer_row::COLUMNS));

#[component]
pub fn TimersTab(
    boss_with_path: BossWithPath,
    encounter_data: EncounterData,
    expanded_timer: WriteSignal<Option<String>>,
    hide_disabled_timers: WriteSignal<bool>,
    on_change: EventHandler<Vec<BossTimerDefinition>>,
    on_refetch: EventHandler<()>,
) -> Element {
    let mut toast = use_toast();
    let guard = use_drawer_guard();
    let mut draft_timer = use_signal(|| None::<BossTimerDefinition>);

    let timers = boss_with_path.boss.timers.clone();
    let builtin_timer_ids = boss_with_path.builtin_timer_ids.clone();
    let modified_timer_ids = boss_with_path.modified_timer_ids.clone();
    let pref_ids: Vec<String> = boss_with_path
        .timer_pref_fields
        .iter()
        .filter(|(_, f)| !f.is_empty())
        .map(|(id, _)| id.clone())
        .collect();
    let disabled_count = timers.iter().filter(|t| !t.enabled).count();

    let origin_of = |id: &str| {
        Origin::of(
            builtin_timer_ids.iter().any(|b| b == id),
            modified_timer_ids.iter().any(|m| m == id),
        )
        .with_prefs(pref_ids.iter().any(|p| p == id))
    };
    let origin_counts = origin_counts(timers.iter().map(|x| origin_of(&x.id)));
    let origin_filter = ENCOUNTER_ORIGIN();
    let mut visible_timers: Vec<BossTimerDefinition> = timers
        .iter()
        .filter(|t| !(hide_disabled_timers() && !t.enabled))
        .filter(|t| origin_filter.is_none_or(|o| origin_of(&t.id) == o))
        .cloned()
        .collect();
    sort_by_column(&mut visible_timers, TIMER_SORT(), timer_row::sort_text);

    let all_hidden = timers.iter().all(|t| t.roles.is_empty());
    let (bwp_bulk, timers_for_bulk) = (boss_with_path.clone(), timers.clone());
    // Turning on skips timers without a sound; with nothing left to turn on, the button turns them all off
    let sounds_to_enable = timers.iter().any(|t| t.audio.file.is_some() && !t.audio.enabled);
    let has_sounds = sounds_to_enable || timers.iter().any(|t| t.audio.enabled);
    let bwp_sounds = boss_with_path.clone();
    let timers_for_paste = timers.clone();
    let (bwp_draft, timers_for_draft) = (boss_with_path.clone(), timers.clone());

    // A new timer or copy opens as an unsaved draft, so its ID can be set before it is created
    let on_duplicate = move |timer: BossTimerDefinition| {
        guard.confirm(move |_| {
            draft_timer.set(Some(BossTimerDefinition {
                id: String::new(),
                name: format!("{} (Copy)", timer.name),
                ..timer.clone()
            }));
            expanded_timer.set(Some(DRAFT_TIMER_ID.to_string()));
        });
    };

    let on_create_draft = move |mut timer: BossTimerDefinition| {
        // Blank = the backend makes one from the boss and name
        timer.id = slug_id(&timer.id);
        let (boss_id, file_path) = (bwp_draft.boss.id.clone(), bwp_draft.file_path.clone());
        let mut current = timers_for_draft.clone();
        spawn(async move {
            match api::create_encounter_item(&boss_id, &file_path, &EncounterItem::Timer(timer)).await {
                Ok(EncounterItem::Timer(created)) => {
                    let created_id = created.id.clone();
                    current.push(created);
                    on_change.call(current);
                    draft_timer.set(None);
                    expanded_timer.set(Some(created_id));
                    toast.show("Created", ToastSeverity::Success);
                }
                Ok(_) => toast.show("Unexpected response type", ToastSeverity::Normal),
                Err(e) => toast.show(e, ToastSeverity::Normal),
            }
        });
    };

    rsx! {
        div { class: "def-tab",
            div { class: "flex items-center justify-between mb-sm editor-tab-header",
                div { class: "flex items-center gap-sm",
                    ListCount { shown: visible_timers.len(), total: timers.len(), noun: "timers" }
                    OriginFilter { selected: origin_filter, counts: origin_counts, kind: "timers", prefs: true, on_pick: move |o| *ENCOUNTER_ORIGIN.write() = o }
                    HideDisabled { hidden: hide_disabled_timers, count: disabled_count, noun: "timers" }
                }
                div { class: "flex items-center gap-sm",
                    LogLimitsHelp {}
                    if !timers.is_empty() {
                        button {
                            class: "btn btn-sm",
                            title: if all_hidden { "Show every timer of this boss for all roles" } else { "Hide every timer of this boss for all roles" },
                            onclick: move |_| {
                                let new_roles: Vec<String> = if all_hidden {
                                    vec!["Tank".into(), "Healer".into(), "Dps".into()]
                                } else {
                                    vec![]
                                };
                                let mut updated = timers_for_bulk.clone();
                                for t in &mut updated {
                                    t.roles = new_roles.clone();
                                }
                                on_change.call(updated);
                                let boss_id = bwp_bulk.boss.id.clone();
                                let file_path = bwp_bulk.file_path.clone();
                                spawn(async move {
                                    if let Err(e) = api::set_all_timer_roles(&boss_id, &file_path, &new_roles).await {
                                        toast.show(format!("Failed to save: {e}"), ToastSeverity::Normal);
                                    }
                                    on_refetch.call(());
                                });
                            },
                            i { class: if all_hidden { "fa-solid fa-eye" } else { "fa-solid fa-eye-slash" } }
                            if all_hidden { " Show All" } else { " Hide All" }
                        }
                    }
                    if has_sounds {
                        button {
                            class: "btn btn-sm",
                            title: if sounds_to_enable { "Turn on sound for every timer of this boss that has a sound picked" } else { "Turn off sound for every timer of this boss" },
                            onclick: move |_| {
                                let (boss_id, file_path) = (bwp_sounds.boss.id.clone(), bwp_sounds.file_path.clone());
                                spawn(async move {
                                    set_sounds(toast, &file_path, Some(&boss_id), sounds_to_enable).await;
                                    on_refetch.call(());
                                });
                            },
                            i { class: if sounds_to_enable { "fa-solid fa-volume-high" } else { "fa-solid fa-volume-xmark" } }
                            if sounds_to_enable { " Sounds On" } else { " Sounds Off" }
                        }
                    }
                    PasteItemButton {
                        kind: "timer",
                        boss: boss_with_path.clone(),
                        on_pasted: move |item| if let EncounterItem::Timer(pasted) = item {
                            let pasted_id = pasted.id.clone();
                            let mut current = timers_for_paste.clone();
                            current.push(pasted);
                            on_change.call(current);
                            expanded_timer.set(Some(pasted_id));
                        },
                    }
                    InlineNameCreator {
                        button_label: "+ New Timer",
                        placeholder: "Timer name...",
                        on_create: move |name: String| {
                            guard.confirm(move |_| {
                                draft_timer.set(Some(default_timer(name.clone())));
                                expanded_timer.set(Some(DRAFT_TIMER_ID.to_string()));
                            });
                        }
                    }
                }
            }

            if visible_timers.is_empty() && draft_timer().is_none() {
                div { class: "empty-state text-sm",
                    if timers.is_empty() { "No timers defined" } else { "No timers match the filters" }
                }
            } else {
                div { class: "def-table",
                    ListHead { cols: "timer-cols", columns: &timer_row::COLUMNS, sort: TIMER_SORT.signal() }
                    div { class: "def-list",
                        if let Some(draft) = draft_timer() {
                            {
                                let is_draft_expanded = expanded_timer().as_deref() == Some(DRAFT_TIMER_ID);
                                rsx! {
                                    TimerRow {
                                        key: "{DRAFT_TIMER_ID}",
                                        is_builtin: false,
                                        is_modified: false,
                                        has_prefs: false,
                                        is_draft: true,
                                        timer: draft,
                                        all_timers: timers.clone(),
                                        boss_with_path: boss_with_path.clone(),
                                        encounter_data: encounter_data.clone(),
                                        expanded: is_draft_expanded,
                                        on_toggle: move |_| {
                                            guard.switch(expanded_timer, (!is_draft_expanded).then(|| DRAFT_TIMER_ID.to_string()));
                                        },
                                        on_change,
                                        on_refetch,
                                        on_collapse: move |_| {
                                            draft_timer.set(None);
                                            expanded_timer.set(None);
                                        },
                                        on_duplicate,
                                        on_create: on_create_draft.clone(),
                                    }
                                }
                            }
                        }
                        for timer in visible_timers {
                            {
                                let timer_key = timer.id.clone();
                                let is_expanded = expanded_timer() == Some(timer_key.clone());
                                rsx! {
                                    TimerRow {
                                        key: "{timer_key}",
                                        is_builtin: builtin_timer_ids.contains(&timer.id),
                                        is_modified: modified_timer_ids.contains(&timer.id),
                                        has_prefs: pref_ids.contains(&timer.id),
                                        timer,
                                        all_timers: timers.clone(),
                                        boss_with_path: boss_with_path.clone(),
                                        encounter_data: encounter_data.clone(),
                                        expanded: is_expanded,
                                        on_toggle: move |_| {
                                            guard.switch(expanded_timer, if is_expanded { None } else { Some(timer_key.clone()) });
                                        },
                                        on_change,
                                        on_refetch,
                                        on_collapse: move |_| expanded_timer.set(None),
                                        on_duplicate,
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

// ─────────────────────────────────────────────────────────────────────────────
// Phase Selector (multi-select dropdown)
// ─────────────────────────────────────────────────────────────────────────────

#[component]
pub fn PhaseSelector(
    selected: Vec<String>,
    available: Vec<(String, String)>,
    on_change: EventHandler<Vec<String>>,
) -> Element {
    let mut dropdown_open = use_signal(|| false);
    let mut dropdown_pos = use_signal(|| (0.0f64, 0.0f64));

    let display = if selected.is_empty() {
        "(all phases)".to_string()
    } else if let [only] = selected.as_slice() {
        available
            .iter()
            .find(|(id, _)| id == only)
            .map_or_else(|| only.clone(), |(_, label)| label.clone())
    } else {
        format!("{} phases", selected.len())
    };

    rsx! {
        div {
            class: "phase-selector",
            button {
                class: "select-trigger min-w-md",
                onclick: move |e| {
                    if !dropdown_open() {
                        let click = e.client_coordinates();
                        let offset = e.element_coordinates();
                        let btn_left = click.x - offset.x;
                        let btn_bottom = click.y - offset.y + 30.0;
                        dropdown_pos.set((btn_left, btn_bottom));
                    }
                    dropdown_open.set(!dropdown_open());
                },
                "{display}"
            }

            if dropdown_open() {
                div {
                    class: "floating-menu",
                    style: "left: {dropdown_pos().0}px; top: {dropdown_pos().1}px;",

                    if available.is_empty() {
                        span { class: "text-muted text-sm", "No phases defined" }
                    } else {
                        label { class: "flex items-center gap-xs text-sm p-xs cursor-pointer",
                            input {
                                r#type: "checkbox",
                                checked: selected.is_empty(),
                                onchange: move |_| {
                                    on_change.call(vec![]);
                                    dropdown_open.set(false);
                                }
                            }
                            "(all phases)"
                        }

                        for (phase_id, phase) in available.iter() {
                            {
                                let phase_id = phase_id.clone();
                                let is_selected = selected.contains(&phase_id);
                                let selected_clone = selected.clone();

                                rsx! {
                                    label { class: "flex items-center gap-xs text-sm p-xs cursor-pointer",
                                        input {
                                            r#type: "checkbox",
                                            checked: is_selected,
                                            onchange: move |_| {
                                                let mut new_selected = selected_clone.clone();
                                                if is_selected {
                                                    new_selected.retain(|p| p != &phase_id);
                                                } else {
                                                    new_selected.push(phase_id.clone());
                                                }
                                                on_change.call(new_selected);
                                            }
                                        }
                                        "{phase}"
                                    }
                                }
                            }
                        }
                    }

                    button {
                        class: "btn btn-sm w-full mt-xs",
                        onclick: move |_| dropdown_open.set(false),
                        "Done"
                    }
                }
            }
        }
    }
}
