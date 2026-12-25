//! Catalogue tab: talent trees, the effect menu, log scans and the import from BARAS

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;

use baras_engine::effects::catalogue::{
    Catalogue, CatalogueState, LogFacts, Move, PickOrigin, TalentKind, TalentPatch, apply_move, disc_key,
    patch_definition, patched_meta, plan_moves, resolve_tree, same_effect, scan_logs, trigger_ids, undo_move,
};
use baras_engine::effects::{DefinitionSet, EffectDefinition, UserEffects, eq_ignoring_toggles};
use baras_engine::game_data::Discipline;
use baras_types::catalogue::{
    CatalogueEffectView, CatalogueRefresh, CatalogueView, EffectMoveView, OverlapChoice, OverlapView, PickSource,
    TalentEvidence, TalentScanSummary, TalentView,
};
use tauri::{AppHandle, State};

use super::effects::{load_effects_with_catalogue, save_user_effects};
use crate::service::{
    ServiceHandle, catalogue_downloads_enabled, catalogue_state_path, load_catalogue, load_catalogue_state,
};

// A full log folder can hold years of raids; the newest files say what is played now
const MAX_SCAN_FILES: usize = 400;

const CATEGORY_ORDER: [&str; 11] = [
    "buff",
    "proc",
    "defensive",
    "hot",
    "dot",
    "debuff",
    "self_debuff",
    "cooldown",
    "tactical",
    "implant",
    "relic",
];

fn parse_discipline(name: &str) -> Result<Discipline, String> {
    Discipline::all()
        .iter()
        .copied()
        .find(|d| format!("{d:?}") == name || d.name() == name)
        .ok_or_else(|| format!("Unknown discipline {name}"))
}

/// Serialize short read-modify-write transactions. Log parsing runs outside the lock.
fn update_state<T>(update: impl FnOnce(&mut CatalogueState) -> (T, bool)) -> Result<T, String> {
    static WRITE_LOCK: Mutex<()> = Mutex::new(());
    let _guard = WRITE_LOCK.lock().map_err(|e| e.to_string())?;
    let path = catalogue_state_path().ok_or("Cannot determine the catalogue state path")?;
    let mut state = CatalogueState::load(&path)?;
    let (result, changed) = update(&mut state);
    if changed {
        state.save(&path)?;
    }
    Ok(result)
}

/// Change the user's effects and the catalogue state together
fn update_effects<T>(
    app_handle: &AppHandle,
    update: impl FnOnce(&Catalogue, &DefinitionSet, &mut UserEffects, &mut CatalogueState) -> Result<T, String>,
) -> Result<T, String> {
    let catalogue = load_catalogue(app_handle);
    update_state(|state| {
        let result = load_effects_with_catalogue(app_handle, &catalogue).and_then(|(bundled, mut user)| {
            let value = update(&catalogue, &bundled, &mut user, state)?;
            save_user_effects(&user)?;
            Ok(value)
        });
        let changed = result.is_ok();
        (result, changed)
    })?
}

fn names(ids: &[String], set: &DefinitionSet) -> Vec<String> {
    let name = |id: &String| set.get(id).map_or_else(|| id.clone(), |d| d.name.clone());
    // Mirrors and per-discipline entries share names
    ids.iter().map(name).collect::<BTreeSet<_>>().into_iter().collect()
}

fn origin(o: PickOrigin) -> PickSource {
    match o {
        PickOrigin::Manual => PickSource::Manual,
        PickOrigin::Log => PickSource::Log,
        PickOrigin::Default => PickSource::Default,
        PickOrigin::Granted => PickSource::Granted,
    }
}

fn snake<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// "30 s · 6 stacks · seen 104×"
fn log_note(l: &LogFacts) -> String {
    let mut parts = Vec::new();
    if let Some(s) = l.duration_secs {
        parts.push(format!("{s} s"));
    }
    if let Some(n) = l.max_stacks {
        parts.push(format!("{n} stacks"));
    }
    parts.push(format!("seen {}×", l.seen));
    parts.join(" · ")
}

/// "Frenzy Cooldown: duration -30 s"
fn describe(patch: &TalentPatch, effects: &DefinitionSet) -> Vec<String> {
    let name = effects
        .get(&patch.effect)
        .map_or(patch.effect.as_str(), |e| e.name.as_str());
    let mut out = Vec::new();
    let mut push = |what: String| out.push(format!("{name}: {what}"));
    for (k, v) in &patch.add {
        match (k.as_str(), v) {
            ("duration_secs", v) => push(format!(
                "duration {:+} s",
                v.as_float().or(v.as_integer().map(|i| i as f64)).unwrap_or(0.0)
            )),
            ("catalogue", toml::Value::Table(t)) => {
                for (mk, mv) in t {
                    let n = mv.as_integer().unwrap_or(0);
                    push(match mk.as_str() {
                        "max_stacks" => format!("{n:+} max stacks"),
                        "charges" => format!("{n:+} charges"),
                        other => format!("{other} {n:+}"),
                    });
                }
            }
            (k, v) => push(format!("{k} {v:+}", v = v.as_float().unwrap_or(0.0))),
        }
    }
    for (k, v) in &patch.set {
        push(format!("{k} = {v}"));
    }
    out
}

fn build_view(
    d: Discipline,
    catalogue: &Catalogue,
    state: &CatalogueState,
    bundled: &DefinitionSet,
    merged: &DefinitionSet,
    user: &UserEffects,
) -> CatalogueView {
    let tree = catalogue.tree(d);
    let resolved: HashMap<String, (bool, PickOrigin)> = tree
        .map(|t| {
            resolve_tree(t, state)
                .into_iter()
                .map(|r| (r.id, (r.taken, r.origin)))
                .collect()
        })
        .unwrap_or_default();

    let talents = tree
        .into_iter()
        .flat_map(|t| t.talents.iter())
        .map(|t| {
            let (taken, from) = resolved.get(&t.id).copied().unwrap_or((false, PickOrigin::Default));
            let evidence = state
                .evidence(d, t.level)
                .filter(|ev| t.kind == TalentKind::Choice && ev.talent == t.id)
                .map(|ev| TalentEvidence {
                    seen: ev.seen.clone(),
                    character: ev.character.clone(),
                    count: ev.count,
                    file: ev.file.clone(),
                });
            TalentView {
                id: t.id.clone(),
                name: t.name.clone(),
                icon: t.icon.clone(),
                ability_id: t.ability_id,
                description: t.description.clone(),
                level: t.level,
                column: t.column,
                kind: snake(&t.kind),
                taken,
                origin: origin(from),
                is_default: t.default,
                detectable: !t.detect.is_empty(),
                evidence,
                changes: t.modifies.iter().flat_map(|p| describe(p, merged)).collect(),
            }
        })
        .collect();

    let moves = plan_moves(catalogue, bundled, merged, user);
    let move_view = |from: &[String], to: Vec<String>, notes: &[String]| EffectMoveView {
        id: from.first().cloned().unwrap_or_default(),
        names: names(from, merged),
        entries: names(&to, merged),
        notes: notes.to_vec(),
        kept: from.iter().all(|id| state.kept.contains(id)),
    };
    // An entry that is on already was chosen by hand: its row settles the overlap
    let untouched = |m: &&Move| !m.to.keys().any(|id| merged.get(id).is_some_and(|e| e.enabled));
    let movable = moves
        .iter()
        .filter(untouched)
        .map(|m| move_view(&m.from, m.to.keys().cloned().collect(), &m.notes))
        .collect();
    let moved = state
        .moved
        .iter()
        .filter(|r| r.can_undo(merged))
        .map(|r| move_view(&r.from, r.to.keys().cloned().collect(), &[]))
        .collect();

    // Patches of this discipline's taken talents, by effect
    let mut patches: HashMap<&str, Vec<(&str, &TalentPatch)>> = HashMap::new();
    if let Some(tree) = tree {
        for t in &tree.talents {
            if resolved.get(&t.id).is_some_and(|r| r.0) {
                for p in &t.modifies {
                    patches.entry(p.effect.as_str()).or_default().push((t.name.as_str(), p));
                }
            }
        }
    }

    // Non-catalogue effects by trigger kind and id, for the overlap check
    let mut others: HashMap<(&str, u64), Vec<&EffectDefinition>> = HashMap::new();
    for o in merged.iter().filter(|o| !catalogue.contains(&o.id)) {
        if o.disciplines.is_empty() || o.disciplines.contains(&d) {
            for id in trigger_ids(o)
                .into_iter()
                .flat_map(|(kind, ids)| ids.into_iter().map(move |id| (kind, id)))
            {
                others.entry(id).or_default().push(o);
            }
        }
    }

    let key = disc_key(d);
    let no_meta = Default::default();
    let mut effects: Vec<CatalogueEffectView> = merged
        .iter()
        .filter(|def| catalogue.contains(&def.id) && def.disciplines.contains(&d))
        .map(|def| {
            let mine = patches.get(def.id.as_str()).map_or(&[][..], Vec::as_slice);
            let list: Vec<&TalentPatch> = mine.iter().map(|(_, p)| *p).collect();
            let meta = patched_meta(catalogue.meta.get(&def.id).unwrap_or(&no_meta), &list);
            // What the tracker gets for this discipline once the effect is on
            let duration = match list.is_empty() {
                true => def.duration_secs,
                false => patch_definition(def, &list, &user.overridden_keys(&def.id))
                    .map_or(def.duration_secs, |p| p.duration_secs),
            };
            let requires = meta.requires_talent.get(&key);
            let mut overlaps: Vec<&EffectDefinition> = trigger_ids(def)
                .into_iter()
                .flat_map(|(kind, ids)| ids.into_iter().map(move |id| (kind, id)))
                .flat_map(|k| others.get(&k).into_iter().flatten().copied())
                .filter(|o| same_effect(def, o))
                .collect();
            overlaps.sort_by(|a, b| a.id.cmp(&b.id));
            overlaps.dedup_by(|a, b| a.id == b.id);
            let log = meta.log.get(&key);
            CatalogueEffectView {
                id: def.id.clone(),
                name: def.name.clone(),
                category: meta.category.clone(),
                description: meta.description.clone(),
                item: meta.item.clone(),
                source: meta.source.clone(),
                enabled: def.enabled,
                icon_id: icon_id(def),
                duration_secs: duration,
                base_duration_secs: def.duration_secs,
                max_stacks: meta.max_stacks,
                display_targets: def.display_targets.iter().map(snake).collect(),
                requires_talent: requires.map(|id| {
                    tree.and_then(|t| t.talent(id))
                        .map_or_else(|| id.clone(), |t| t.name.clone())
                }),
                talent_taken: requires.is_none_or(|id| resolved.get(id).is_some_and(|r| r.0)),
                talent_changes: mine
                    .iter()
                    .flat_map(|(talent, p)| describe(p, merged).into_iter().map(move |c| format!("{talent} → {c}")))
                    .collect(),
                user_modified: bundled.get(&def.id).is_some_and(|b| !eq_ignoring_toggles(def, b)),
                log_note: log.map(log_note),
                log_disagrees: log.is_some_and(|l| l.verdict == "exceeds"),
                overlaps: overlaps
                    .into_iter()
                    .map(|o| OverlapView {
                        id: o.id.clone(),
                        name: o.name.clone(),
                        enabled: o.enabled,
                        origin: match bundled.get(&o.id) {
                            Some(b) if !eq_ignoring_toggles(o, b) => "edited",
                            Some(_) => "built_in",
                            None => "yours",
                        }
                        .to_string(),
                    })
                    .collect(),
                overlap_notes: moves
                    .iter()
                    .find(|m| m.to.contains_key(&def.id))
                    .map_or_else(Vec::new, |m| m.notes.clone()),
            }
        })
        .collect();
    let rank = |c: &str| {
        CATEGORY_ORDER
            .iter()
            .position(|x| *x == c)
            .unwrap_or(CATEGORY_ORDER.len())
    };
    effects.sort_by(|a, b| {
        rank(&a.category)
            .cmp(&rank(&b.category))
            .then_with(|| a.name.cmp(&b.name))
    });

    CatalogueView {
        discipline: format!("{d:?}"),
        display: d.name().to_string(),
        class_name: d.class().name().to_string(),
        mirror: tree.and_then(|t| t.mirror).map(|m| format!("{m:?}")),
        talents,
        effects,
        scanned_at: state.scanned_at.clone(),
        scanned_files: state.scanned_files,
        downloads: catalogue_downloads_enabled(),
        movable,
        moved,
    }
}

fn icon_id(def: &EffectDefinition) -> Option<i64> {
    def.icon_ability_id
        .or_else(|| trigger_ids(def).and_then(|(_, ids)| ids.into_iter().min()))
        .map(|id| id as i64)
}

// ─────────────────────────────────────────────────────────────────────────────
// Commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn refresh_effect_catalogue(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
) -> Result<CatalogueRefresh, String> {
    crate::service::refresh_catalogue(&app_handle, &service).await
}

#[tauri::command]
pub async fn get_catalogue_view(app_handle: AppHandle, discipline: String) -> Result<CatalogueView, String> {
    let d = parse_discipline(&discipline)?;
    let catalogue = load_catalogue(&app_handle);
    let (bundled, user) = load_effects_with_catalogue(&app_handle, &catalogue)?;
    let merged = user.apply(&bundled);
    Ok(build_view(
        d,
        &catalogue,
        &load_catalogue_state()?,
        &bundled,
        &merged,
        &user,
    ))
}

/// Pick a talent by hand (`None` clears the pick: logs or the default decide again)
#[tauri::command]
pub async fn set_talent_pick(
    service: State<'_, ServiceHandle>,
    discipline: String,
    level: u8,
    talent: Option<String>,
) -> Result<(), String> {
    let d = parse_discipline(&discipline)?;
    update_state(|state| {
        state.set_pick(d, level, talent);
        ((), true)
    })?;
    let _ = service.reload_effect_definitions().await;
    Ok(())
}

/// Read the newest logs for the talents each discipline used; `latest_only` reads just the
/// newest one (cheap, done whenever the tab opens so the last fight counts)
#[tauri::command]
pub async fn scan_talent_logs(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    latest_only: Option<bool>,
) -> Result<TalentScanSummary, String> {
    let latest_only = latest_only.unwrap_or(false);
    let dir = PathBuf::from(service.config().await.log_directory);
    if !dir.is_dir() {
        return Err("Set the combat log folder in Settings first".to_string());
    }
    let catalogue = load_catalogue(&app_handle);
    let (scanned, mut scan) = tauri::async_runtime::spawn_blocking(move || {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map_err(|e| format!("Cannot list combat logs: {e}"))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("combat_") && n.ends_with(".txt"))
            })
            .collect();
        // File names carry the start time, so name order is time order
        files.sort();
        let keep = if latest_only { 1 } else { MAX_SCAN_FILES };
        let newest = files.split_off(files.len().saturating_sub(keep));
        let mut scanned = CatalogueState::default();
        let scan = scan_logs(&newest, &catalogue.trees, &mut scanned);
        Ok::<_, String>((scanned, scan))
    })
    .await
    .map_err(|e| e.to_string())??;
    update_state(|state| {
        state.merge_evidence(scanned, &mut scan);
        if !latest_only {
            state.scanned_at = Some(chrono::Local::now().format("%Y-%m-%d %H:%M").to_string());
            state.scanned_files = scan.files;
        }
        ((), scan.updated > 0 || !latest_only)
    })?;
    if scan.rows > 0 || !latest_only {
        let _ = service.reload_effect_definitions().await;
    }
    Ok(TalentScanSummary {
        files: scan.files,
        events: scan.events,
        rows: scan.rows,
    })
}

/// Switch effects over to their catalogue entries, settings included; `ids` name the moves.
/// Returns the names of the effects that were switched off.
#[tauri::command]
pub async fn move_effects(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    ids: Vec<String>,
) -> Result<Vec<String>, String> {
    let moved = update_effects(&app_handle, |catalogue, bundled, user, state| {
        let wanted = |m: &Move| m.from.iter().any(|id| ids.contains(id));
        run_moves(catalogue, bundled, user, state, wanted)
    })?;
    let _ = service.reload_effect_definitions().await;
    Ok(moved)
}

fn run_moves(
    catalogue: &Catalogue,
    bundled: &DefinitionSet,
    user: &mut UserEffects,
    state: &mut CatalogueState,
    wanted: impl Fn(&Move) -> bool,
) -> Result<Vec<String>, String> {
    let merged = user.apply(bundled);
    let mut from = Vec::new();
    for m in plan_moves(catalogue, bundled, &merged, user)
        .iter()
        .filter(|m| wanted(m))
    {
        let record = apply_move(m, bundled, user).map_err(|e| e.to_string())?;
        from.extend(record.from.iter().cloned());
        state.kept.retain(|id| !record.from.contains(id));
        state.moved.push(record);
    }
    Ok(names(&from, &merged))
}

/// Turn the old effects of these moves back on and their entries off
#[tauri::command]
pub async fn undo_effect_moves(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    ids: Vec<String>,
) -> Result<(), String> {
    update_effects(&app_handle, |_, bundled, user, state| {
        let (undo, stay): (Vec<_>, Vec<_>) = std::mem::take(&mut state.moved)
            .into_iter()
            .partition(|r| r.from.iter().any(|id| ids.contains(id)));
        state.moved = stay;
        for record in &undo {
            undo_move(record, bundled, user).map_err(|e| e.to_string())?;
        }
        Ok(())
    })?;
    let _ = service.reload_effect_definitions().await;
    Ok(())
}

/// Keep these effects as they are: they are no longer offered for a move
#[tauri::command]
pub async fn keep_effects(app_handle: AppHandle, ids: Vec<String>) -> Result<(), String> {
    let catalogue = load_catalogue(&app_handle);
    let (bundled, user) = load_effects_with_catalogue(&app_handle, &catalogue)?;
    let moves = plan_moves(&catalogue, &bundled, &user.apply(&bundled), &user);
    update_state(|state| {
        let kept = moves.into_iter().filter(|m| m.from.iter().any(|id| ids.contains(id)));
        state.kept.extend(kept.flat_map(|m| m.from));
        ((), true)
    })
}

/// A catalogue entry and existing effects track the same thing: choose which stay on.
/// The entry takes over the settings of the effects it replaces, whose names are returned.
#[tauri::command]
pub async fn resolve_catalogue_overlap(
    app_handle: AppHandle,
    service: State<'_, ServiceHandle>,
    effect_id: String,
    choice: OverlapChoice,
) -> Result<Vec<String>, String> {
    let moved = update_effects(&app_handle, |catalogue, bundled, user, state| {
        resolve_overlap(catalogue, bundled, user, state, &effect_id, choice)
    })?;
    let _ = service.reload_effect_definitions().await;
    Ok(moved)
}

fn resolve_overlap(
    catalogue: &Catalogue,
    bundled: &DefinitionSet,
    user: &mut UserEffects,
    state: &mut CatalogueState,
    effect_id: &str,
    choice: OverlapChoice,
) -> Result<Vec<String>, String> {
    let entry = bundled
        .get(effect_id)
        .filter(|_| catalogue.contains(effect_id))
        .ok_or_else(|| format!("No catalogue effect {effect_id}"))?;
    let is_mine = |o: &&EffectDefinition| !catalogue.contains(&o.id) && same_effect(entry, o);
    let moved = match choice {
        OverlapChoice::Catalogue => {
            let moved = run_moves(catalogue, bundled, user, state, |m| m.to.contains_key(effect_id))?;
            // The plan prefers another entry for the same effect: replace yours with just this one
            let merged = user.apply(bundled);
            let from: Vec<String> = merged.enabled().filter(is_mine).map(|o| o.id.clone()).collect();
            if let Some(look) = from.first().cloned() {
                let m = Move {
                    to: [(effect_id.to_string(), look)].into(),
                    from,
                    notes: Vec::new(),
                };
                let record = apply_move(&m, bundled, user).map_err(|e| e.to_string())?;
                let moved = names(&record.from, &merged);
                state.moved.push(record);
                moved
            } else {
                moved
            }
        }
        OverlapChoice::Mine => {
            if let Some(i) = state.moved.iter().position(|r| r.to.contains_key(effect_id)) {
                undo_move(&state.moved.remove(i), bundled, user).map_err(|e| e.to_string())?;
            }
            Vec::new()
        }
        OverlapChoice::Both => Vec::new(),
    };
    let merged = user.apply(bundled);
    let mut set = |def: &EffectDefinition, on: bool| -> Result<(), String> {
        if def.enabled != on {
            let mut def = def.clone();
            def.enabled = on;
            user.upsert(&def, bundled.get(&def.id)).map_err(|e| e.to_string())?;
        }
        Ok(())
    };
    if let Some(now) = merged.get(effect_id) {
        set(now, choice != OverlapChoice::Mine)?;
    }
    let mine: Vec<&EffectDefinition> = merged.iter().filter(is_mine).collect();
    // Leave alone what is off on purpose, unless nothing would be on
    if choice != OverlapChoice::Catalogue && !mine.iter().any(|o| o.enabled) {
        for effect in &mine {
            set(effect, true)?;
        }
    }
    if choice == OverlapChoice::Mine {
        state.kept.extend(mine.iter().map(|o| o.id.clone()));
    }
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: &str = "sorcerer_sage.affliction";

    fn shipped() -> (Catalogue, DefinitionSet) {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions");
        let catalogue = Catalogue::load_snapshot(&root.join("catalogue")).unwrap();
        let mut bundled = DefinitionSet::new();
        let fixed = include_str!("../../../../crates/baras-engine/src/effects/catalogue/test_built_ins.toml");
        let fixed: baras_engine::effects::DefinitionConfig = toml::from_str(fixed).unwrap();
        bundled.add_definitions(fixed.effects, false);
        bundled.add_from_dir(&root.join("effects"));
        bundled.add_definitions(catalogue.effects.clone(), false);
        (catalogue, bundled)
    }

    #[test]
    fn overlap_choices_never_leave_a_dot_untracked_or_tracked_twice() {
        let (catalogue, bundled) = shipped();
        let (mut user, mut state) = (UserEffects::default(), CatalogueState::default());
        let mut choose = |choice| {
            let moved = resolve_overlap(&catalogue, &bundled, &mut user, &mut state, ENTRY, choice).unwrap();
            let merged = user.apply(&bundled);
            let on = [ENTRY, "affliction", "weaken_mind"].map(|id| merged.get(id).unwrap().enabled);
            (moved, on, state.moved.len(), state.kept.len())
        };
        let (moved, on, records, _) = choose(OverlapChoice::Catalogue);
        assert_eq!(moved, ["Affliction", "Weaken Mind"]);
        assert_eq!((on, records), ([true, false, false], 1));
        let (_, on, records, kept) = choose(OverlapChoice::Mine);
        assert_eq!((on, records, kept), ([false, true, true], 0, 2));
        assert_eq!(choose(OverlapChoice::Both).1, [true, true, true]);
        // Both were on: the entry keeps its settings, yours go off
        assert_eq!(choose(OverlapChoice::Catalogue).1, [true, false, false]);
    }

    #[test]
    fn a_second_entry_for_an_effect_takes_its_settings_too() {
        let (catalogue, bundled) = shipped();
        let id = "bounty_hunter_trooper.energy_shield";
        let (mut user, mut state) = (UserEffects::default(), CatalogueState::default());
        let mut mine = bundled.get("energy_shield_buff").unwrap().clone();
        mine.color = Some([1, 2, 3, 255]);
        mine.display_targets = vec![baras_engine::effects::DisplayTarget::EffectsB];
        user.upsert(&mine, bundled.get("energy_shield_buff")).unwrap();
        let moved = resolve_overlap(
            &catalogue,
            &bundled,
            &mut user,
            &mut state,
            id,
            OverlapChoice::Catalogue,
        )
        .unwrap();
        assert!(!moved.is_empty());
        let merged = user.apply(&bundled);
        assert!(merged.get(id).is_some_and(|e| e.enabled && e.color == mine.color));
        assert!(!merged.get("energy_shield_buff").unwrap().enabled);
    }

    #[test]
    fn keeping_yours_does_not_turn_on_what_was_off() {
        let (catalogue, bundled) = shipped();
        let (mut user, mut state) = (UserEffects::default(), CatalogueState::default());
        let mut off = bundled.get("weaken_mind").unwrap().clone();
        off.enabled = false;
        user.upsert(&off, bundled.get("weaken_mind")).unwrap();
        resolve_overlap(&catalogue, &bundled, &mut user, &mut state, ENTRY, OverlapChoice::Mine).unwrap();
        let merged = user.apply(&bundled);
        assert!(merged.get("affliction").unwrap().enabled && !merged.get("weaken_mind").unwrap().enabled);
    }

    #[test]
    fn the_view_offers_moves_once() {
        let (catalogue, bundled) = shipped();
        let (mut user, mut state) = (UserEffects::default(), CatalogueState::default());
        let view = |user: &UserEffects, state: &CatalogueState| {
            build_view(
                Discipline::Madness,
                &catalogue,
                state,
                &bundled,
                &user.apply(&bundled),
                user,
            )
        };
        let before = view(&user, &state);
        assert!(before.movable.len() > 40 && before.moved.is_empty());
        run_moves(&catalogue, &bundled, &mut user, &mut state, |m| m.notes.is_empty()).unwrap();
        let after = view(&user, &state);
        assert!(after.movable.iter().all(|m| !m.notes.is_empty()), "{:?}", after.movable);
        assert_eq!(before.movable.len(), after.movable.len() + after.moved.len());
        let row = after.effects.iter().find(|e| e.id == ENTRY).unwrap();
        assert!(row.enabled && row.overlaps.iter().all(|o| !o.enabled));
    }
}
