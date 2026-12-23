//! Catalogue tab: every effect worth tracking for one discipline, generated from game data,
//! beside its talent tree. Talents come from your pick, then your logs, then the game default.

use baras_types::catalogue::{CatalogueEffectView, CatalogueView, OverlapChoice, PickSource, TalentView};
use dioxus::prelude::*;

use super::ability_icon::{AbilityIcon, NamedIcon};
use super::catalogue_moves::{MoveAction, MoveBanner, MoveReview};
use super::discipline_selector::ALL_DISCIPLINES;
use super::effect_form::EffectEditForm;
use super::toggle_switch::ToggleSwitch;
use crate::api;
use crate::components::editor_drawer::{DiscardPrompt, layout_style, provide_drawer_guard};
use crate::components::toast::{ToastManager, ToastSeverity, use_toast};
use crate::types::EffectListItem;

const CATEGORIES: [(&str, &str); 11] = [
    ("buff", "Buffs"),
    ("proc", "Procs"),
    ("defensive", "Defensives"),
    ("hot", "HoTs"),
    ("dot", "DoTs"),
    ("debuff", "Debuffs"),
    ("self_debuff", "On you"),
    ("cooldown", "Cooldowns"),
    ("tactical", "Tacticals"),
    ("implant", "Implants"),
    ("relic", "Relics"),
];

/// Display name for a discipline enum name ("KineticCombat" → "Kinetic Combat")
fn display_name(enum_name: &str) -> String {
    ALL_DISCIPLINES
        .iter()
        .flat_map(|(_, names)| names.iter())
        .find(|n| n.replace(' ', "") == enum_name)
        .map_or_else(|| enum_name.to_string(), |n| n.to_string())
}

fn toast_err<T>(mut toast: ToastManager, r: Result<T, String>) -> Option<T> {
    r.map_err(|e| toast.show(e, ToastSeverity::Normal)).ok()
}

#[component]
pub fn CataloguePanel(player_discipline: Option<String>) -> Element {
    let guard = provide_drawer_guard();
    let toast = use_toast();
    let mut discipline = use_signal(|| player_discipline.clone().unwrap_or_else(|| "Annihilation".to_string()));
    let mut view = use_signal(|| None::<CatalogueView>);
    let mut category = use_signal(|| None::<&'static str>);
    let mut only_on = use_signal(|| false);
    let mut search = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut revision = use_signal(|| 0u32);
    let mut reviewing = use_signal(|| false);
    // The entry open in the drawer, as stored
    let mut editing = use_signal(|| None::<EffectListItem>);

    api::use_tauri_event("catalogue-updated", move |_| {
        if let Ok(mut revision) = revision.try_write() {
            *revision += 1;
        }
    });

    use_effect(move || {
        let d = discipline();
        let requested_revision = revision();
        spawn(async move {
            let result = api::get_catalogue_view(&d).await;
            if *discipline.peek() == d
                && *revision.peek() == requested_revision
                && let Some(v) = toast_err(toast, result)
            {
                view.set(Some(v));
            }
            // A row toggle or a move changed the open entry: the form follows
            let open = editing.peek().as_ref().map(|e| e.id.clone());
            if let Some(id) = open
                && let Ok(e) = api::get_effect_definition(&id).await
                && editing.peek().as_ref().is_some_and(|now| now.id == e.id && *now != e)
            {
                editing.set(Some(e));
            }
        });
    });
    let configure = move |id: String| {
        guard.confirm(move |_| {
            let id = id.clone();
            spawn(async move {
                if let Some(e) = toast_err(toast, api::get_effect_definition(&id).await) {
                    editing.set(Some(e));
                }
            });
        });
    };
    let on_move = move |action: MoveAction| {
        busy.set(true);
        spawn(async move {
            let mut t = toast;
            match action {
                MoveAction::Move(ids) => {
                    if let Some(names) = toast_err(t, api::move_effects(&ids).await) {
                        t.show(
                            format!("Moved to the catalogue: {}", names.join(", ")),
                            ToastSeverity::Success,
                        );
                    }
                }
                MoveAction::Undo(ids) => {
                    if toast_err(t, api::undo_effect_moves(&ids).await).is_some() {
                        t.show("Your old effects are back on".to_string(), ToastSeverity::Success);
                    }
                }
                MoveAction::Keep(ids) => {
                    toast_err(t, api::keep_effects(&ids).await);
                }
            }
            busy.set(false);
            revision += 1;
        });
    };
    let on_save = move |updated: EffectListItem| {
        spawn(async move {
            let mut t = toast;
            if toast_err(t, api::update_effect_definition(&updated).await).is_some() {
                t.show("Saved".to_string(), ToastSeverity::Success);
                editing.set(Some(updated));
                revision += 1;
            }
        });
    };
    let on_reset = move |id: String| {
        spawn(async move {
            let mut t = toast;
            if toast_err(t, api::delete_effect_definition(&id).await).is_some() {
                t.show("Back to the catalogue's settings".to_string(), ToastSeverity::Success);
                revision += 1;
            }
        });
    };
    let reload = move |_: ()| revision += 1;

    // The newest log on opening, so the last fight's talents count; quiet when it cannot be read
    use_hook(move || {
        spawn(async move {
            if api::scan_talent_logs(true).await.is_ok() {
                revision += 1;
            }
        });
    });

    let scan = move |_| {
        busy.set(true);
        spawn(async move {
            let mut t = toast;
            if let Some(s) = toast_err(t, api::scan_talent_logs(false).await) {
                let msg = format!("Read {} log files: {} talent rows changed", s.files, s.rows);
                t.show(msg, ToastSeverity::Success);
            }
            busy.set(false);
            revision += 1;
        });
    };
    let refresh = move |_| {
        busy.set(true);
        spawn(async move {
            let mut t = toast;
            match api::refresh_effect_catalogue().await {
                Ok(result) => {
                    let msg = if result.updated {
                        format!("Updated effect catalogue to {}", result.version)
                    } else {
                        format!("Effect catalogue {} is up to date", result.version)
                    };
                    t.show(msg, ToastSeverity::Success);
                    revision += 1;
                }
                Err(e) => t.show(format!("Could not refresh catalogue: {e}"), ToastSeverity::Normal),
            }
            busy.set(false);
        });
    };

    let Some(v) = view() else {
        return rsx! {
            section { class: "catalogue-page" }
        };
    };
    let query = search().to_lowercase();
    let shown: Vec<CatalogueEffectView> = v
        .effects
        .iter()
        .filter(|e| category().is_none_or(|c| e.category == c))
        .filter(|e| !only_on() || e.enabled)
        .filter(|e| query.is_empty() || e.name.to_lowercase().contains(&query))
        .cloned()
        .collect();
    let on_count = v.effects.iter().filter(|e| e.enabled).count();
    let scanned = match &v.scanned_at {
        Some(at) => format!("Talents read from {} log files on {at}", v.scanned_files),
        None => "Talents not read from your logs yet".to_string(),
    };
    let current = display_name(&v.discipline);
    let open_id = editing().map(|e| e.id);
    let open_view = v.effects.iter().find(|e| Some(&e.id) == open_id.as_ref()).cloned();

    rsx! {
        div { class: "editor-layout", style: layout_style(),
        DiscardPrompt {}
        if reviewing() {
            MoveReview {
                movable: v.movable.clone(),
                moved: v.moved.clone(),
                busy: busy(),
                on_action: on_move,
                on_close: move |_| reviewing.set(false),
            }
        }
        section { class: "editor-main catalogue-page",
            div { class: "catalogue-header",
                h3 { "Catalogue" }
                select {
                    class: "catalogue-discipline",
                    title: "Discipline",
                    onchange: move |e| discipline.set(e.value()),
                    for (group, names) in ALL_DISCIPLINES.iter() {
                        optgroup { label: *group,
                            for name in names.iter() {
                                option { value: *name, selected: current == *name, "{name}" }
                            }
                        }
                    }
                }
                if let Some(m) = v.mirror.clone() {
                    button {
                        class: "btn btn-sm",
                        title: "The other faction's mirror discipline",
                        onclick: move |_| discipline.set(display_name(&m)),
                        i { class: "fa-solid fa-right-left" }
                        " {display_name(&m)}"
                    }
                }
                span { class: "catalogue-scanned", "{scanned}" }
                div { class: "catalogue-actions",
                    if v.downloads {
                        button {
                            class: "btn",
                            disabled: busy(),
                            onclick: refresh,
                            i { class: "fa-solid fa-rotate" }
                            " Refresh catalogue"
                        }
                    }
                    if !v.movable.is_empty() || !v.moved.is_empty() {
                        button {
                            class: "btn",
                            title: "Which of your effects the catalogue can take over, and which it has",
                            onclick: move |_| reviewing.set(true),
                            i { class: "fa-solid fa-right-left" }
                            " Your effects"
                        }
                    }
                    button {
                        class: "btn",
                        disabled: busy(),
                        title: "Read your combat logs for the talents each discipline used",
                        onclick: scan,
                        i { class: "fa-solid fa-magnifying-glass" }
                        " Read talents from logs"
                    }
                }
            }
            MoveBanner {
                movable: v.movable.clone(),
                busy: busy(),
                on_action: on_move,
                on_review: move |_| reviewing.set(true),
            }
            div { class: "catalogue-body",
                div { class: "catalogue-effects",
                    div { class: "catalogue-filters",
                        div { class: "filter-pills",
                            button {
                                class: if category().is_none() { "seg active" } else { "seg" },
                                onclick: move |_| category.set(None),
                                "All {v.effects.len()}"
                            }
                            for (key, label) in CATEGORIES {
                                if v.effects.iter().any(|e| e.category == key) {
                                    button {
                                        class: if category() == Some(key) { "seg active" } else { "seg" },
                                        onclick: move |_| category.set(Some(key)),
                                        "{label}"
                                    }
                                }
                            }
                        }
                        input {
                            class: "catalogue-search",
                            r#type: "search",
                            placeholder: "Search",
                            value: "{search}",
                            oninput: move |e| search.set(e.value()),
                        }
                        ToggleSwitch {
                            label: format!("Only on ({on_count})"),
                            checked: only_on(),
                            on_change: move |on| only_on.set(on),
                        }
                    }
                    div { class: "catalogue-list",
                        if shown.is_empty() {
                            p { class: "hint", "Nothing matches." }
                        }
                        for e in shown {
                            CatalogueRow {
                                key: "{e.id}",
                                open: open_id.as_ref() == Some(&e.id),
                                effect: e.clone(),
                                on_changed: reload,
                                on_configure: configure,
                            }
                        }
                    }
                }
                TalentPanel { talents: v.talents.clone(), discipline: v.discipline.clone(), on_changed: reload }
            }
        }
        if let Some(e) = editing() {
            EffectEditForm {
                key: "{e.id}",
                effect: e.clone(),
                is_bundled: e.is_bundled,
                is_user_override: e.is_user_override,
                compact: true,
                intro: rsx! {
                    if let Some(entry) = open_view {
                        EntryIntro { effect: entry }
                    }
                },
                on_save,
                on_delete: move |_| on_reset(e.id.clone()),
                on_close: move |_| editing.set(None),
            }
        }
        }
    }
}

/// What the entry is, above its settings
#[component]
fn EntryIntro(effect: CatalogueEffectView) -> Element {
    rsx! {
        div { class: "catalogue-intro",
            if let Some(d) = &effect.description {
                p { "{d}" }
            }
            if let Some(item) = &effect.item {
                p { class: "catalogue-row-item", "From {item_kind(&effect.category)} {item}" }
            }
            for change in effect.talent_changes.iter() {
                p { class: "catalogue-row-talent", "{change}" }
            }
            if !effect.talent_changes.is_empty() {
                p { class: "hint", "Your talents adjust this entry. A duration you set below is used as it is." }
            }
        }
    }
}

fn facts(e: &CatalogueEffectView) -> String {
    let mut out = Vec::new();
    match (e.duration_secs, e.base_duration_secs) {
        (Some(d), Some(b)) if (d - b).abs() > 0.01 => out.push(format!("{d} s (base {b} s)")),
        (Some(d), _) => out.push(format!("{d} s")),
        _ => {}
    }
    if let Some(n) = e.max_stacks {
        out.push(format!("{n} stacks"));
    }
    out.push(match e.display_targets.is_empty() {
        true => "on no overlay".to_string(),
        false => e.display_targets.join(", ").replace('_', " "),
    });
    out.join(" · ")
}

fn item_kind(category: &str) -> &'static str {
    match category {
        "tactical" => "tactical",
        "implant" => "implant",
        "relic" => "relic",
        _ => "item",
    }
}

fn current_choice(e: &CatalogueEffectView) -> Option<OverlapChoice> {
    let mine = e.overlaps.iter().any(|o| o.enabled);
    match (e.enabled, mine) {
        (true, true) => Some(OverlapChoice::Both),
        (true, false) => Some(OverlapChoice::Catalogue),
        (false, true) => Some(OverlapChoice::Mine),
        (false, false) => None,
    }
}

#[component]
fn CatalogueRow(
    effect: CatalogueEffectView,
    open: bool,
    on_changed: EventHandler<()>,
    on_configure: EventHandler<String>,
) -> Element {
    let toast = use_toast();
    let chosen = current_choice(&effect);
    let choose = move |choice: OverlapChoice, id: String| {
        spawn(async move {
            let mut t = toast;
            if let Some(names) = toast_err(t, api::resolve_catalogue_overlap(&id, choice).await)
                && !names.is_empty()
            {
                let msg = format!("Took over your settings from {}, now switched off", names.join(", "));
                t.show(msg, ToastSeverity::Success);
            }
            on_changed.call(());
        });
    };
    // Yours still track this
    let replaces = effect.overlaps.iter().any(|o| o.enabled);
    let id = effect.id.clone();
    let toggle = move |on: bool| {
        let id = id.clone();
        if on && replaces {
            return choose(OverlapChoice::Catalogue, id);
        }
        spawn(async move {
            toast_err(
                toast,
                api::set_effect_toggles(std::slice::from_ref(&id), Some(on), None).await,
            );
            on_changed.call(());
        });
    };
    let source = match effect.source.as_str() {
        "curated" => "curated",
        "log" => "from logs",
        _ => "game data",
    };
    let row_class = match (effect.enabled, open) {
        (_, true) => "catalogue-row on open",
        (true, _) => "catalogue-row on",
        _ => "catalogue-row",
    };

    rsx! {
        div { class: row_class,
            div { class: "catalogue-row-main",
                AbilityIcon { ability_id: effect.icon_id.unwrap_or(0), size: 28, fallback: effect.name.clone() }
                div { class: "catalogue-row-text",
                    div { class: "catalogue-row-name", title: "{effect.description.as_deref().unwrap_or_default()}",
                        "{effect.name}"
                        span { class: "catalogue-badge", title: "Where the values come from", "{source}" }
                        if effect.user_modified {
                            span { class: "catalogue-badge edited", title: "You changed this entry", "edited" }
                        }
                    }
                    div { class: "catalogue-row-facts", "{facts(&effect)}" }
                    if let Some(item) = &effect.item {
                        div { class: "catalogue-row-item", title: "{effect.description.as_deref().unwrap_or_default()}",
                            i { class: "fa-solid fa-gem" }
                            " From {item_kind(&effect.category)} {item}"
                        }
                    }
                    if let Some(note) = &effect.log_note {
                        div {
                            class: if effect.log_disagrees { "catalogue-row-log disagrees" } else { "catalogue-row-log" },
                            title: if effect.log_disagrees { "Logs saw more than the game data says" } else { "What combat logs showed" },
                            i { class: "fa-solid fa-scroll" }
                            " Logs: {note}"
                        }
                    }
                    for change in effect.talent_changes.iter() {
                        div { class: "catalogue-row-talent",
                            i { class: "fa-solid fa-diagram-project" }
                            " {change}"
                        }
                    }
                    if let Some(t) = &effect.requires_talent {
                        div { class: if effect.talent_taken { "catalogue-row-needs" } else { "catalogue-row-needs missing" },
                            if effect.talent_taken {
                                "From talent {t}"
                            } else {
                                "Needs talent {t}, not picked"
                            }
                        }
                    }
                }
                if effect.enabled {
                    button {
                        class: "btn btn-sm",
                        title: "Overlays, color, text, sound, alert and duration",
                        onclick: {
                            let id = effect.id.clone();
                            move |_| on_configure.call(id.clone())
                        },
                        i { class: "fa-solid fa-sliders" }
                        " Set up"
                    }
                }
                ToggleSwitch {
                    label: String::new(),
                    title: if effect.enabled { "Tracked: click to stop" } else { "Not tracked: click to track" },
                    checked: effect.enabled,
                    on_change: toggle,
                }
            }
            if replaces {
                div { class: "catalogue-overlap",
                    span { class: "catalogue-overlap-text",
                        i { class: "fa-solid fa-code-compare" }
                        " Also tracked by "
                        for (i, o) in effect.overlaps.iter().enumerate() {
                            if i > 0 {
                                ", "
                            }
                            strong { "{o.name}" }
                            {
                                let origin = match o.origin.as_str() {
                                    "yours" => "yours",
                                    "edited" => "edited built-in",
                                    _ => "built-in",
                                };
                                let state = if o.enabled { "on" } else { "off" };
                                rsx! { " ({origin}, {state})" }
                            }
                        }
                        for note in effect.overlap_notes.iter() {
                            div { class: "catalogue-review-note", "{note}" }
                        }
                    }
                    div { class: "filter-pills",
                        for (choice, label, tip) in [
                            (OverlapChoice::Mine, "Keep mine", "Keep your effect, leave this one off"),
                            (OverlapChoice::Catalogue, "Use this", "Track this entry with your settings, turn yours off"),
                            (OverlapChoice::Both, "Both", "Keep both on"),
                        ] {
                            button {
                                class: if chosen == Some(choice) { "seg active" } else { "seg" },
                                title: tip,
                                onclick: {
                                    let id = effect.id.clone();
                                    move |_| choose(choice, id.clone())
                                },
                                "{label}"
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn TalentPanel(talents: Vec<TalentView>, discipline: String, on_changed: EventHandler<()>) -> Element {
    let mut levels: Vec<u8> = talents.iter().filter(|t| t.column > 0).map(|t| t.level).collect();
    levels.sort_unstable_by(|a, b| b.cmp(a));
    levels.dedup();
    let at = |level: u8, column: u8| -> Vec<TalentView> {
        talents
            .iter()
            .filter(|t| t.level == level && t.column == column)
            .cloned()
            .collect()
    };
    let core: Vec<TalentView> = talents
        .iter()
        .filter(|t| t.column == 0 && !t.changes.is_empty())
        .cloned()
        .collect();
    let disc = discipline;

    rsx! {
        aside { class: "talent-panel",
            div { class: "talent-panel-head",
                h4 { "Talents" }
                div { class: "talent-legend",
                    span { class: "talent-dot manual" }
                    "You"
                    span { class: "talent-dot log" }
                    "Logs"
                    span { class: "talent-dot default" }
                    "Default"
                }
            }
            p { class: "hint", "Click a talent to pick it; click your pick again to hand it back to the logs." }
            if levels.is_empty() {
                p { class: "hint", "No talent tree for this discipline." }
            }
            div { class: "talent-grid",
                for level in levels {
                    div { class: "talent-level", key: "lvl-{level}", "{level}" }
                    for column in 1..=3u8 {
                        div { class: "talent-slot", key: "slot-{level}-{column}",
                            for t in at(level, column) {
                                TalentCell { key: "{t.id}", talent: t.clone(), discipline: disc.clone(), on_changed }
                            }
                        }
                    }
                    div { class: "talent-slot talent-passives",
                        for t in at(level, 4) {
                            TalentCell { key: "{t.id}", talent: t.clone(), discipline: disc.clone(), on_changed }
                        }
                    }
                }
            }
            if !core.is_empty() {
                h5 { class: "talent-core-title", "Always active" }
                div { class: "talent-core",
                    for t in core {
                        TalentCell { key: "{t.id}", talent: t.clone(), discipline: disc.clone(), on_changed }
                    }
                }
            }
        }
    }
}

fn tooltip(t: &TalentView) -> String {
    let mut lines = vec![format!("{} (level {})", t.name, t.level)];
    if let Some(d) = &t.description {
        lines.push(d.clone());
        lines.push(String::new());
    }
    let state = match (t.kind.as_str(), t.taken, t.origin) {
        ("choice", true, PickSource::Manual) => "Picked by you".to_string(),
        ("choice", true, PickSource::Log) => match &t.evidence {
            Some(ev) => format!(
                "Seen in your logs: {} on {} ({}×, {})",
                ev.seen, ev.character, ev.count, ev.file
            ),
            None => "Seen in your logs".to_string(),
        },
        ("choice", true, _) => "Game default: nothing in your logs says otherwise".to_string(),
        ("choice", false, _) => "Not picked".to_string(),
        _ => "Always taken".to_string(),
    };
    lines.push(state);
    if t.kind == "choice" && !t.detectable {
        lines.push("Logs cannot show this pick".to_string());
    }
    lines.extend(t.changes.iter().map(|c| format!("Changes {c}")));
    lines.join("\n")
}

#[component]
fn TalentCell(talent: TalentView, discipline: String, on_changed: EventHandler<()>) -> Element {
    let toast = use_toast();
    let is_choice = talent.kind == "choice";
    let origin = match talent.origin {
        PickSource::Manual => "manual",
        PickSource::Log => "log",
        PickSource::Default => "default",
        PickSource::Granted => "granted",
    };
    let class = format!(
        "talent-cell {} {}",
        if talent.taken { "taken" } else { "not-taken" },
        if is_choice { "choice" } else { "fixed" }
    );
    let tip = tooltip(&talent);
    let clear = talent.taken && talent.origin == PickSource::Manual;
    let (id, level) = (talent.id.clone(), talent.level);
    let pick = move |_| {
        if !is_choice {
            return;
        }
        let (d, id) = (discipline.clone(), id.clone());
        spawn(async move {
            let talent = (!clear).then_some(id.as_str());
            toast_err(toast, api::set_talent_pick(&d, level, talent).await);
            on_changed.call(());
        });
    };
    rsx! {
        button { class: "{class}", title: "{tip}", onclick: pick,
            NamedIcon { name: talent.icon.clone(), fallback_id: talent.ability_id, label: talent.name.clone(), size: 36 }
            if is_choice && talent.taken {
                span { class: "talent-dot {origin}" }
            }
        }
    }
}
