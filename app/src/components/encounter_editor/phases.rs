use dioxus::prelude::*;

use crate::api;
use crate::components::def_list::{
    ColSort, Column, HideDisabled, ListCount, ListHead, NoteMark, name_sort, sort_by_column,
};
use crate::components::editor_common::{ENCOUNTER_ORIGIN, Origin, OriginBadge, OriginFilter, origin_counts};
use crate::components::editor_drawer::use_drawer_guard;
use crate::types::{BossWithPath, EncounterItem, PhaseDefinition, Trigger};

use super::InlineNameCreator;
use super::item_clipboard::PasteItemButton;
use super::phase_form::PhaseEditForm;
use super::tabs::EncounterData;

// ─────────────────────────────────────────────────────────────────────────────
// Phases Tab
// ─────────────────────────────────────────────────────────────────────────────

fn default_phase(name: String) -> PhaseDefinition {
    PhaseDefinition {
        id: String::new(),
        name,
        enabled: true,
        display_text: None,
        note: None,
        start_trigger: Trigger::CombatStart,
        end_trigger: None,
        preceded_by: None,
        conditions: vec![],
        counter_condition: None,
        resets_counters: vec![],
        difficulties: vec![],
    }
}

const COLUMNS: [Column; 4] = [
    Column::new("Name", "", "Sort by name"),
    Column::new("Starts on", "col-dim", "The game event that starts the phase"),
    Column::new("Ends on", "col-dim col-drop-2", "The game event that ends the phase"),
    Column::BLANK,
];

fn end_label(p: &PhaseDefinition) -> Option<&'static str> {
    p.end_trigger.as_ref().map(|t| t.label())
}

fn sort_text(col: usize, p: &PhaseDefinition) -> String {
    match col {
        1 => p.start_trigger.label().to_string(),
        2 => end_label(p).unwrap_or_default().to_string(),
        _ => p.name.clone(),
    }
}

static PHASE_SORT: GlobalSignal<ColSort> = Signal::global(|| name_sort(&COLUMNS));

#[component]
pub fn PhasesTab(
    boss_with_path: BossWithPath,
    encounter_data: EncounterData,
    expanded_phase: WriteSignal<Option<String>>,
    hide_disabled_phases: WriteSignal<bool>,
    on_change: EventHandler<Vec<PhaseDefinition>>,
    on_refetch: EventHandler<()>,
    on_status: EventHandler<(String, bool)>,
) -> Element {
    let guard = use_drawer_guard();
    let phases = boss_with_path.boss.phases.clone();
    let builtin_phase_ids = boss_with_path.builtin_phase_ids.clone();
    let modified_phase_ids = boss_with_path.modified_phase_ids.clone();

    let disabled_count = phases.iter().filter(|p| !p.enabled).count();

    let mut visible_phases: Vec<PhaseDefinition> = if hide_disabled_phases() {
        phases.iter().filter(|p| p.enabled).cloned().collect()
    } else {
        phases.clone()
    };
    let origin_of = |id: &str| {
        Origin::of(
            builtin_phase_ids.iter().any(|b| b == id),
            modified_phase_ids.iter().any(|m| m == id),
        )
    };
    let origin_counts = origin_counts(phases.iter().map(|x| origin_of(&x.id)));
    let origin_filter = ENCOUNTER_ORIGIN();
    visible_phases.retain(|x| origin_filter.is_none_or(|o| origin_of(&x.id) == o));
    sort_by_column(&mut visible_phases, PHASE_SORT(), sort_text);

    rsx! {
        div { class: "def-tab",
            div { class: "flex items-center justify-between mb-sm editor-tab-header",
                div { class: "flex items-center gap-sm",
                    ListCount { shown: visible_phases.len(), total: phases.len(), noun: "phases" }
                    OriginFilter { selected: origin_filter, counts: origin_counts, kind: "phases", on_pick: move |o| *ENCOUNTER_ORIGIN.write() = o }
                    HideDisabled { hidden: hide_disabled_phases, count: disabled_count, noun: "phases" }
                }
                {
                    let bwp = boss_with_path.clone();
                    let phases_for_create = phases.clone();
                    let phases_for_paste = phases.clone();
                    rsx! {
                        div { class: "flex items-center gap-sm",
                            PasteItemButton {
                                kind: "phase",
                                boss: bwp.clone(),
                                on_status,
                                on_pasted: move |item| if let EncounterItem::Phase(pasted) = item {
                                    let pasted_key = pasted.id.clone();
                                    let mut current = phases_for_paste.clone();
                                    current.push(pasted);
                                    on_change.call(current);
                                    expanded_phase.set(Some(pasted_key));
                                },
                            }
                            InlineNameCreator {
                                button_label: "+ New Phase",
                                placeholder: "Phase name...",
                                on_create: move |name: String| {
                                    let phases_clone = phases_for_create.clone();
                                    let boss_id = bwp.boss.id.clone();
                                    let file_path = bwp.file_path.clone();
                                    let phase = default_phase(name);
                                    let item = EncounterItem::Phase(phase);
                                    spawn(async move {
                                        match api::create_encounter_item(&boss_id, &file_path, &item).await {
                                            Ok(EncounterItem::Phase(created)) => {
                                                let created_id = created.id.clone();
                                                let mut current = phases_clone;
                                                current.push(created);
                                                on_change.call(current);
                                                expanded_phase.set(Some(created_id));
                                                on_status.call(("Created".to_string(), false));
                                            }
                                            Ok(_) => on_status.call(("Unexpected response type".to_string(), true)),
                                            Err(e) => on_status.call((e, true)),
                                        }
                                    });
                                }
                            }
                        }
                    }
                }
            }

            if visible_phases.is_empty() {
                if phases.is_empty() {
                    div { class: "empty-state text-sm", "No phases defined" }
                } else {
                    div { class: "empty-state text-sm", "No phases match the filters" }
                }
            } else {
                div { class: "def-table",
                    ListHead { cols: "phase-cols", columns: &COLUMNS, sort: PHASE_SORT.signal() }
                    div { class: "def-list",
                        for phase in visible_phases {
                            {
                                let phase_key = phase.id.clone();
                                let is_expanded = expanded_phase() == Some(phase_key.clone());
                                let phases_for_row = phases.clone();
                                let phase_is_builtin = builtin_phase_ids.contains(&phase.id);
                                let phase_is_modified = modified_phase_ids.contains(&phase.id);

                                rsx! {
                                    PhaseRow {
                                        key: "{phase_key}",
                                        phase: phase.clone(),
                                        all_phases: phases_for_row,
                                        is_builtin: phase_is_builtin,
                                        is_modified: phase_is_modified,
                                        boss_with_path: boss_with_path.clone(),
                                        expanded: is_expanded,
                                        encounter_data: encounter_data.clone(),
                                        on_toggle: move |_| {
                                            guard.switch(expanded_phase, if is_expanded { None } else { Some(phase_key.clone()) });
                                        },
                                        on_change: on_change,
                                        on_refetch: on_refetch,
                                        on_status: on_status,
                                        on_collapse: move |_| expanded_phase.set(None),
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
// Phase Row
// ─────────────────────────────────────────────────────────────────────────────

#[component]
fn PhaseRow(
    phase: PhaseDefinition,
    all_phases: Vec<PhaseDefinition>,
    is_builtin: bool,
    is_modified: bool,
    boss_with_path: BossWithPath,
    expanded: bool,
    encounter_data: EncounterData,
    on_toggle: EventHandler<()>,
    on_change: EventHandler<Vec<PhaseDefinition>>,
    on_refetch: EventHandler<()>,
    on_status: EventHandler<(String, bool)>,
    on_collapse: EventHandler<()>,
) -> Element {
    let mut is_dirty = use_signal(|| false);

    rsx! {
        div { class: "list-item", class: if expanded { "expanded" }, class: if !phase.enabled { "item-disabled" },
            div {
                class: "list-item-header def-row phase-cols",
                onclick: move |_| on_toggle.call(()),

                span { class: "col-name", title: "{phase.id}",
                    span { class: "def-name truncate", "{phase.name}" }
                    NoteMark { note: phase.note.clone() }
                    if expanded && is_dirty() {
                        span { class: "unsaved-indicator", title: "Unsaved changes" }
                    }
                }
                span { class: "col-dim truncate", "{phase.start_trigger.label()}" }
                span { class: "col-dim col-drop-2 truncate",
                    if let Some(end) = end_label(&phase) {
                        "{end}"
                    } else {
                        span { class: "text-muted", title: "Ends when another phase starts", "Next Phase" }
                    }
                }
                OriginBadge { origin: Origin::of(is_builtin, is_modified), kind: "phase" }
            }

            if expanded {
                {
                    let all_phases_for_save = all_phases.clone();
                    let all_phases_for_delete = all_phases.clone();
                    let bwp_for_save = boss_with_path.clone();
                    let bwp_for_delete = boss_with_path.clone();
                    let is_reset = is_builtin || is_modified;
                    rsx! {
                        PhaseEditForm {
                            phase: phase.clone(),
                            all_phases: all_phases,
                            is_builtin: is_builtin,
                            is_modified: is_modified,
                            encounter_data: encounter_data,
                            on_dirty: move |dirty: bool| is_dirty.set(dirty),
                            on_save: move |updated: PhaseDefinition| {
                                let mut current = all_phases_for_save.clone();
                                if let Some(idx) = current.iter().position(|p| p.id == updated.id) {
                                    current[idx] = updated.clone();
                                    on_change.call(current);
                                }
                                on_status.call(("Saving...".to_string(), false));
                                let boss_id = bwp_for_save.boss.id.clone();
                                let file_path = bwp_for_save.file_path.clone();
                                let item = EncounterItem::Phase(updated);
                                spawn(async move {
                                    match api::update_encounter_item(&boss_id, &file_path, &item, None).await {
                                        Ok(_) => {
                                            on_status.call(("Saved".to_string(), false));
                                            on_refetch.call(());
                                        }
                                        Err(_) => on_status.call(("Failed to save".to_string(), true)),
                                    }
                                });
                            },
                            on_delete: {
                                let all_phases = all_phases_for_delete.clone();
                                move |phase_to_delete: PhaseDefinition| {
                                    let all_phases = all_phases.clone();
                                    let boss_id = bwp_for_delete.boss.id.clone();
                                    let file_path = bwp_for_delete.file_path.clone();
                                    spawn(async move {
                                        match api::delete_encounter_item("phase", &phase_to_delete.id, &boss_id, &file_path).await {
                                            Ok(_) => {
                                                if is_reset {
                                                    on_status.call(("Reset to built-in".to_string(), false));
                                                    on_collapse.call(());
                                                    on_refetch.call(());
                                                } else {
                                                    let updated: Vec<_> = all_phases.iter()
                                                        .filter(|p| p.id != phase_to_delete.id)
                                                        .cloned()
                                                        .collect();
                                                    on_change.call(updated);
                                                    on_collapse.call(());
                                                    on_status.call(("Deleted".to_string(), false));
                                                }
                                            }
                                            Err(err) => {
                                                on_status.call((err, true));
                                            }
                                        }
                                    });
                                }
                            },
                            on_close: on_collapse,
                        }
                    }
                }
            }
        }
    }
}
