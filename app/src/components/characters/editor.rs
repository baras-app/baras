//! Add / edit one character: the fields the logs cannot know, plus manual
//! lockout marks for kills made without logging.

use std::collections::BTreeMap;

use dioxus::prelude::*;

use baras_types::characters::{
    CHARACTER_NOTE_MAX, CLASSES, CREW_SKILLS, CharacterRecord, CharacterRow, Faction, IconLabel, Lockout, MAX_CLASSES,
    ManualLock, OperationRef, TimerCount,
};

use crate::api;
use crate::components::class_icons::get_class_icon;
use crate::components::{NumberInput, ToastSeverity, use_toast};

use super::lockouts::{tier_short, until};

const SERVER_OPTIONS: &str = "character-server-options";
/// Select value that switches the guild field to typing a new name
const NEW_GUILD: &str = "__new_guild__";
const OPERATION_OPTIONS: &str = "character-operation-options";
const TIERS: &[(&str, &str)] = &[
    ("Story", "Story Mode"),
    ("Veteran", "Veteran Mode"),
    ("Master", "Master Mode"),
];

/// What the editor opens on: a saved or discovered row, or nothing (new)
#[derive(Clone, PartialEq)]
pub struct EditTarget {
    pub record: CharacterRecord,
    pub previous_key: Option<String>,
    pub lockouts: Vec<Lockout>,
    pub timers: Vec<TimerCount>,
    /// The row's classes, logged ones included
    pub classes: Vec<String>,
}

impl From<&CharacterRow> for EditTarget {
    fn from(row: &CharacterRow) -> Self {
        Self {
            record: CharacterRecord {
                name: row.name.clone(),
                server: row.server.clone(),
                // Auto-derived classes stay auto until the user picks
                classes: if row.classes_auto {
                    Vec::new()
                } else {
                    row.classes.iter().map(|c| c.name.clone()).collect()
                },
                crew_skills: row.crew_skills.clone(),
                guild: row.guild.clone(),
                faction: Some(row.faction).filter(|f| *f != Faction::Unknown),
                note: row.note.clone(),
                manual_locks: Vec::new(),
                timers: row
                    .timers
                    .iter()
                    .filter(|t| t.manual != 0)
                    .map(|t| (t.area_id, t.manual))
                    .collect(),
                geared: row.geared.clone(),
            },
            previous_key: Some(row.key.clone()),
            lockouts: row.lockouts.clone(),
            timers: row.timers.clone(),
            classes: row.classes.iter().map(|c| c.name.clone()).collect(),
        }
    }
}

/// `i`-th filled slot, "" when empty. Selects mark their option `selected`
/// rather than setting `value`: a value set before the options mount is dropped.
fn slot(v: &[String], i: usize) -> &str {
    v.get(i).map_or("", String::as_str)
}

fn set_slot(v: &mut Vec<String>, i: usize, value: String) {
    while v.len() <= i {
        v.push(String::new());
    }
    v[i] = value;
}

#[component]
pub fn CharacterEditor(
    target: EditTarget,
    servers: Vec<String>,
    /// Guilds already entered on other characters
    guilds: Vec<String>,
    operations: Vec<OperationRef>,
    /// Operations with a timed run, for the timers section
    timer_operations: Vec<OperationRef>,
    class_disciplines: BTreeMap<String, Vec<IconLabel>>,
    on_close: EventHandler<()>,
    /// Something was written; the roster should reload
    on_saved: EventHandler<()>,
) -> Element {
    let mut toast = use_toast();
    let mut rec = use_signal(|| target.record.clone());
    let mut faction = use_signal(|| target.record.faction);
    let key = target.previous_key.clone();
    // A pick list of the guilds already entered; typing only for a new one
    let has_guilds = !guilds.is_empty();
    let mut guild_typing =
        use_signal(|| !has_guilds || !(target.record.guild.is_empty() || guilds.contains(&target.record.guild)));
    let is_new = key.is_none();
    let manual: Vec<Lockout> = target.lockouts.iter().filter(|l| l.manual).cloned().collect();
    let mut lock_op = use_signal(String::new);
    let mut lock_tier = use_signal(|| "Master".to_string());

    let save = move |_| {
        let mut record = rec.read().clone();
        record.faction = *faction.read();
        record.classes.retain(|c| !c.is_empty());
        record.crew_skills.retain(|c| !c.is_empty());
        let previous = key.clone();
        spawn(async move {
            match api::save_character(&record, previous.as_deref()).await {
                Ok(_) => {
                    on_saved.call(());
                    on_close.call(());
                }
                Err(e) => toast.show(format!("Failed to save the character: {e}"), ToastSeverity::Normal),
            }
        });
    };

    let lock_key = target.previous_key.clone();
    let add_lock = {
        let operations = operations.clone();
        move |_| {
            let Some(key) = lock_key.clone() else { return };
            let operation = lock_op.read().trim().to_string();
            if operation.is_empty() {
                return;
            }
            let area_id = operations.iter().find(|o| o.name == operation).map_or(0, |o| o.area_id);
            let lock = ManualLock {
                operation,
                area_id,
                tier: lock_tier.read().clone(),
                marked_ms: js_sys::Date::now() as i64,
            };
            spawn(async move {
                match api::add_manual_lock(&key, &lock).await {
                    Ok(true) => {
                        lock_op.set(String::new());
                        on_saved.call(());
                        on_close.call(());
                    }
                    _ => toast.show("Failed to save the lockout", ToastSeverity::Normal),
                }
            });
        }
    };

    // The selects show the logged styles until the user picks; an untouched
    // record keeps `classes` empty, so it goes on following the logs
    let mut styles_picked = use_signal(|| !target.record.classes.is_empty());
    let logged: Vec<String> = target.classes.iter().take(MAX_CLASSES).cloned().collect();
    let shown = if styles_picked() {
        rec.read().classes.clone()
    } else {
        logged.clone()
    };
    let mut styles: Vec<String> = rec.read().classes.iter().filter(|c| !c.is_empty()).cloned().collect();
    if styles.is_empty() {
        styles = target.classes.clone();
    }
    styles.dedup();

    rsx! {
        div { class: "modal-overlay", onclick: move |_| on_close.call(()),
            div { class: "modal-content character-editor", onclick: move |e| e.stop_propagation(),
                div { class: "modal-header",
                    h3 { if is_new { "Add Character" } else { "Edit Character" } }
                    button { title: "Close", class: "btn btn-xs btn-ghost", onclick: move |_| on_close.call(()), i { class: "fa-solid fa-xmark" } }
                }
                div { class: "character-form",
                    div { class: "form-row",
                        label { "Name" }
                        input { r#type: "text", value: "{rec.read().name}", autofocus: is_new, oninput: move |e| rec.write().name = e.value() }
                    }
                    div { class: "form-row",
                        label { "Server" }
                        input { r#type: "text", list: SERVER_OPTIONS, placeholder: "Star Forge", value: "{rec.read().server}", oninput: move |e| rec.write().server = e.value() }
                        datalist { id: SERVER_OPTIONS, for s in servers.iter() { option { value: "{s}" } } }
                    }
                    div { class: "form-row",
                        label { "Faction" }
                        select {
                            onchange: move |e| faction.set(match e.value().as_str() { "republic" => Some(Faction::Republic), "empire" => Some(Faction::Empire), _ => None }),
                            option { value: "", selected: matches!(*faction.read(), None | Some(Faction::Unknown)), "Not Set" }
                            option { value: "republic", selected: *faction.read() == Some(Faction::Republic), "Republic" }
                            option { value: "empire", selected: *faction.read() == Some(Faction::Empire), "Empire" }
                        }
                    }
                    div { class: "form-row",
                        label { "Guild" }
                        if guild_typing() {
                            input {
                                r#type: "text",
                                value: "{rec.read().guild}",
                                autofocus: has_guilds,
                                oninput: move |e| rec.write().guild = e.value(),
                                // Left empty: back to the list
                                onblur: move |_| if has_guilds && rec.read().guild.trim().is_empty() { guild_typing.set(false) },
                            }
                        } else {
                            select {
                                onchange: move |e| if e.value() == NEW_GUILD {
                                    rec.write().guild.clear();
                                    guild_typing.set(true);
                                } else {
                                    rec.write().guild = e.value();
                                },
                                option { value: "", selected: rec.read().guild.is_empty(), "None" }
                                for g in guilds.iter() { option { value: "{g}", selected: rec.read().guild == *g, "{g}" } }
                                option { value: NEW_GUILD, "New Guild…" }
                            }
                        }
                    }
                    div { class: "form-row span-2",
                        label { "Combat Styles" }
                        div { class: "character-slots",
                            for i in 0..MAX_CLASSES {
                                {
                                    let logged = logged.clone();
                                    rsx! {
                                        select {
                                            onchange: move |e| {
                                                if !styles_picked() {
                                                    rec.write().classes = logged.clone();
                                                    styles_picked.set(true);
                                                }
                                                set_slot(&mut rec.write().classes, i, e.value());
                                            },
                                            option { value: "", "—" }
                                            for c in CLASSES.iter() { option { value: "{c}", selected: slot(&shown, i) == *c, "{c}" } }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if !styles.is_empty() {
                        div { class: "form-row span-2",
                            label { "Disciplines Geared" }
                            div { class: "char-icons",
                                for style in styles.iter() {
                                    span { class: "char-gear-group", key: "{style}",
                                        for d in class_disciplines.get(style).into_iter().flatten() {
                                            {
                                                let on = rec.read().geared.contains(&d.name);
                                                let name = d.name.clone();
                                                rsx! {
                                                    button {
                                                        r#type: "button",
                                                        class: if on { "char-gear active" } else { "char-gear" },
                                                        title: "{d.name}",
                                                        "aria-pressed": "{on}",
                                                        onclick: move |_| {
                                                            let geared = &mut rec.write().geared;
                                                            if !geared.remove(&name) {
                                                                geared.insert(name.clone());
                                                            }
                                                        },
                                                        if let Some(src) = get_class_icon(&d.icon) { img { src: *src, alt: "{d.name}" } }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "form-row span-2",
                        label { "Crew Skills" }
                        div { class: "character-slots",
                            for i in 0..3usize {
                                select { onchange: move |e| set_slot(&mut rec.write().crew_skills, i, e.value()),
                                    option { value: "", "—" }
                                    for s in CREW_SKILLS.iter() { option { value: "{s}", selected: slot(&rec.read().crew_skills, i) == *s, "{s}" } }
                                }
                            }
                        }
                    }
                    div { class: "form-row span-2",
                        label { "Note" }
                        textarea { rows: "3", maxlength: "{CHARACTER_NOTE_MAX}", value: "{rec.read().note}", oninput: move |e| rec.write().note = e.value() }
                    }
                    if !timer_operations.is_empty() {
                        div { class: "form-row span-2 character-timers",
                            label { "Timers" span { class: "hint", " · add timed runs cleared without logging" } }
                            div { class: "character-timer-grid",
                                div { class: "character-timer-row character-timer-head",
                                    span {}
                                    span { title: "Timed runs found in your logs", "Logged" }
                                    span { title: "Added by hand; negative to discount logged runs", "Adjust" }
                                }
                                for o in timer_operations.iter() {
                                    {
                                        let area_id = o.area_id;
                                        let logged = target.timers.iter().find(|t| t.area_id == area_id).map_or(0, |t| t.logged);
                                        let added = rec.read().timers.get(&area_id).copied().unwrap_or(0);
                                        rsx! {
                                            div { class: "character-timer-row", key: "{area_id}",
                                                span { class: "character-timer-op", "{o.name}" }
                                                span { class: "character-timer-logged", "{logged}" }
                                                // Never below minus the logged count: the total stays at or above zero
                                                NumberInput {
                                                    value: added as f64,
                                                    min: -(logged as f64),
                                                    max: 999.0,
                                                    on_change: move |v: f64| {
                                                        let n = v.round() as i32;
                                                        let mut r = rec.write();
                                                        if n != 0 { r.timers.insert(area_id, n); } else { r.timers.remove(&area_id); }
                                                    },
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if !is_new {
                        div { class: "form-row span-2 character-locks",
                            label { "Manual Lockouts" span { class: "hint", " · for kills made without logging" } }
                            for l in manual.iter() {
                                {
                                    let (op, tier, key) = (l.operation.clone(), l.tier.clone(), target.previous_key.clone().unwrap_or_default());
                                    let label = format!("{} · {} · resets in {}", l.operation, tier_short(&l.tier), until(l.expires_ms));
                                    rsx! {
                                        div { class: "character-lock-row",
                                            span { "{label}" }
                                            button { class: "btn btn-xs btn-ghost", title: "Clear this mark",
                                                onclick: move |_| {
                                                    let (key, op, tier) = (key.clone(), op.clone(), tier.clone());
                                                    spawn(async move {
                                                        if api::clear_manual_lock(&key, &op, &tier).await.is_ok() {
                                                            on_saved.call(());
                                                            on_close.call(());
                                                        }
                                                    });
                                                },
                                                i { class: "fa-solid fa-xmark" }
                                            }
                                        }
                                    }
                                }
                            }
                            div { class: "character-lock-add",
                                input { r#type: "text", list: OPERATION_OPTIONS, placeholder: "Operation", value: "{lock_op}", oninput: move |e| lock_op.set(e.value()) }
                                datalist { id: OPERATION_OPTIONS, for o in operations.iter() { option { value: "{o.name}" } } }
                                select { onchange: move |e| lock_tier.set(e.value()),
                                    for (t, label) in TIERS.iter() { option { value: "{t}", selected: *lock_tier.read() == *t, "{label}" } }
                                }
                                button { class: "btn btn-xs", onclick: add_lock, i { class: "fa-solid fa-lock" } " Mark Locked" }
                            }
                        }
                    }
                }
                div { class: "modal-footer form-actions",
                    button { class: "btn btn-ghost", onclick: move |_| on_close.call(()), "Cancel" }
                    button { class: "btn btn-primary", disabled: rec.read().name.trim().is_empty(), onclick: save, "Save" }
                }
            }
        }
    }
}
