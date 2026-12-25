//! Catalogue tab: talent trees, the effect menu, log scans and moving effects over

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Mutex;

use baras_engine::effects::catalogue::{
    Catalogue, CatalogueState, LogFacts, Move, ResolvedTalent, Talent, TalentPatch, apply_move, disc_key,
    patched_duration, patched_stacks, plan_moves, resolve_tree, same_effect, scan_logs, set_enabled, taken_patches,
    undo_move,
};
use baras_engine::effects::{DefinitionSet, EffectDefinition, UserEffects, eq_ignoring_toggles};
use baras_engine::game_data::Discipline;
use baras_engine::log::game_log_started;
use baras_types::catalogue::{
    CATEGORIES, CatalogueEffectView, CatalogueView, EffectMoveView, LogScan, OverlapChoice, OverlapView, RowEvidence,
    TalentKind, TalentView,
};
use tauri::{AppHandle, State};

use super::effects::{load_effects, save_user_effects};
use crate::service::{ServiceHandle, catalogue_state_path, load_catalogue, load_catalogue_state};

// A full log folder can hold years of raids; the newest files say what is played now
const MAX_SCAN_FILES: usize = 400;

/// By its display name or its enum name
fn parse_discipline(name: &str) -> Result<Discipline, String> {
    let by_key = || Discipline::all().iter().copied().find(|d| disc_key(*d) == name);
    Discipline::from_name(name)
        .or_else(by_key)
        .ok_or_else(|| format!("Unknown discipline {name}"))
}

/// Serialize short read-modify-write transactions. Log parsing runs outside the lock.
fn update_state<T>(update: impl FnOnce(&mut CatalogueState) -> Result<T, String>) -> Result<T, String> {
    static WRITE_LOCK: Mutex<()> = Mutex::new(());
    let _guard = WRITE_LOCK.lock().map_err(|e| e.to_string())?;
    let path = catalogue_state_path().ok_or("Cannot determine the catalogue state path")?;
    let before = CatalogueState::load(&path)?;
    let mut state = before.clone();
    let result = update(&mut state)?;
    if state != before {
        state.save(&path)?;
    }
    Ok(result)
}

/// Change the user's effects and the catalogue state together
fn update_effects<T>(
    app_handle: &AppHandle,
    update: impl FnOnce(&Catalogue, &DefinitionSet, &mut UserEffects, &mut CatalogueState) -> Result<T, String>,
) -> Result<T, String> {
    update_state(|state| {
        let (bundled, mut user) = load_effects(app_handle)?;
        let value = update(load_catalogue(app_handle), &bundled, &mut user, state)?;
        save_user_effects(&user)?;
        Ok(value)
    })
}

fn names<'a>(ids: impl IntoIterator<Item = &'a String>, set: &DefinitionSet) -> Vec<String> {
    let name = |id: &String| set.get(id).map_or_else(|| id.clone(), |d| d.name.clone());
    // Mirrors and per-discipline entries share names
    ids.into_iter().map(name).collect::<BTreeSet<_>>().into_iter().collect()
}

/// "30 s · 6 stacks · seen 104×"
fn log_note(l: &LogFacts) -> String {
    let secs = l.duration_secs.map(|s| format!("{s} s"));
    let stacks = l.max_stacks.map(|n| format!("{n} stacks"));
    let parts: Vec<_> = [secs, stacks, Some(format!("seen {}×", l.seen))]
        .into_iter()
        .flatten()
        .collect();
    parts.join(" · ")
}

/// "Frenzy Cooldown: duration -30 s"
fn describe(patch: &TalentPatch, effects: &DefinitionSet) -> Vec<String> {
    let name = effects.get(&patch.effect).map_or(&patch.effect, |e| &e.name);
    let (secs, counts) = (patch.add.duration_secs, &patch.add.catalogue);
    [
        (secs != 0.0).then(|| format!("{name}: duration {secs:+} s")),
        (counts.max_stacks != 0).then(|| format!("{name}: {:+} max stacks", counts.max_stacks)),
        (counts.charges != 0).then(|| format!("{name}: {:+} charges", counts.charges)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn build_view(
    d: Discipline,
    catalogue: &Catalogue,
    state: &CatalogueState,
    bundled: &DefinitionSet,
    merged: &DefinitionSet,
    user: &UserEffects,
) -> Result<CatalogueView, String> {
    let tree = catalogue.tree(d).ok_or("The effect catalogue could not be loaded")?;
    let resolved = resolve_tree(tree, state);
    let patches = taken_patches(tree, state);
    let talent_view = |r: &ResolvedTalent| {
        let t = r.talent;
        let seen = |ev: &&RowEvidence| t.kind == TalentKind::Choice && ev.talent == t.id;
        TalentView {
            id: t.id.clone(),
            name: t.name.clone(),
            icon: t.icon.clone(),
            ability_id: t.ability_id,
            description: t.description.clone(),
            level: t.level,
            column: t.column,
            kind: t.kind,
            taken: r.taken,
            origin: r.origin,
            detectable: !t.detect.is_empty(),
            evidence: state.evidence(d, t.level).filter(seen).cloned(),
            changes: t.modifies.iter().flat_map(|p| describe(p, merged)).collect(),
        }
    };

    let moves = plan_moves(catalogue, bundled, merged, user);
    let move_view = |from: &[String], to: &BTreeMap<String, String>, notes: &[String]| EffectMoveView {
        id: from.first().cloned().unwrap_or_default(),
        names: names(from, merged),
        entries: names(to.keys(), merged),
        notes: notes.to_vec(),
        kept: from.iter().all(|id| state.kept.contains(id)),
    };
    // An entry that is on already was chosen by hand: its row settles the overlap
    let untouched = |m: &&Move| !m.to.keys().any(|id| merged.get(id).is_some_and(|e| e.enabled));

    let mut others: Vec<_> = merged.iter().filter(|o| !catalogue.contains(&o.id)).collect();
    others.retain(|o| o.matches_discipline(Some(&d)));
    others.sort_by(|a, b| a.id.cmp(&b.id));
    let overlap_view = |o: &&EffectDefinition| OverlapView {
        name: o.name.clone(),
        enabled: o.enabled,
        origin: match bundled.get(&o.id) {
            Some(b) if !eq_ignoring_toggles(o, b) => "edited built-in",
            Some(_) => "built-in",
            None => "yours",
        }
        .to_string(),
    };
    let effect_view = |def: &EffectDefinition| {
        let meta = catalogue.meta.get(&def.id)?;
        let mine = patches.get(def.id.as_str()).map_or(&[][..], Vec::as_slice);
        let changes = |(talent, p): &(&Talent, &TalentPatch)| {
            let from = format!("{} → ", talent.name);
            describe(p, merged)
                .into_iter()
                .map(move |change| from.clone() + &change)
        };
        let requires = meta.requires_talent.get(&disc_key(d));
        let log = meta.log.get(&disc_key(d));
        Some(CatalogueEffectView {
            id: def.id.clone(),
            name: def.name.clone(),
            category: meta.category.clone(),
            description: meta.description.clone(),
            item: meta.item.clone(),
            source: meta.source.clone(),
            enabled: def.enabled,
            icon_id: def.uptime_icon_id() as i64,
            // What the tracker gets for this discipline once the effect is on
            duration_secs: patched_duration(def, mine, user).or(def.duration_secs),
            base_duration_secs: def.duration_secs,
            max_stacks: patched_stacks(meta, mine),
            display_targets: def.display_targets.clone(),
            requires_talent: requires.map(|id| tree.talent(id).map_or(id, |t| &t.name).clone()),
            talent_taken: requires.is_none_or(|id| resolved.iter().any(|r| r.taken && r.talent.id == *id)),
            talent_changes: mine.iter().flat_map(changes).collect(),
            user_modified: bundled.get(&def.id).is_some_and(|b| !eq_ignoring_toggles(def, b)),
            log_note: log.map(log_note),
            log_disagrees: log.is_some_and(|l| l.verdict == "exceeds"),
            overlaps: others
                .iter()
                .filter(|o| same_effect(def, o))
                .map(overlap_view)
                .collect(),
            overlap_notes: moves
                .iter()
                .find(|m| m.to.contains_key(&def.id))
                .map_or_else(Vec::new, |m| m.notes.clone()),
        })
    };
    let on_discipline = merged.iter().filter(|def| def.disciplines.contains(&d));
    let mut effects: Vec<_> = on_discipline.filter_map(effect_view).collect();
    let rank = |category: &str| CATEGORIES.iter().position(|(key, _)| *key == category);
    effects.sort_by_cached_key(|e| (rank(&e.category), e.name.clone()));

    Ok(CatalogueView {
        discipline: disc_key(d),
        mirror: tree.mirror.map(disc_key),
        talents: resolved.iter().map(talent_view).collect(),
        effects,
        scanned_at: state.scanned_at.clone(),
        scanned_files: state.scanned_files,
        movable: moves
            .iter()
            .filter(untouched)
            .map(|m| move_view(&m.from, &m.to, &m.notes))
            .collect(),
        moved: state
            .moved
            .iter()
            .filter(|r| r.can_undo(merged))
            .map(|r| move_view(&r.from, &r.to, &[]))
            .collect(),
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// Commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_catalogue_view(app_handle: AppHandle, discipline: String) -> Result<CatalogueView, String> {
    let d = parse_discipline(&discipline)?;
    let (bundled, user) = load_effects(&app_handle)?;
    let (catalogue, state) = (load_catalogue(&app_handle), load_catalogue_state()?);
    build_view(d, catalogue, &state, &bundled, &user.apply(&bundled), &user)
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
        Ok(())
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
    latest_only: bool,
) -> Result<LogScan, String> {
    let dir = PathBuf::from(service.config().await.log_directory);
    if !dir.is_dir() {
        return Err("Set the combat log folder in Settings first".to_string());
    }
    let catalogue = load_catalogue(&app_handle);
    let (read, found) = tauri::async_runtime::spawn_blocking(move || {
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("Cannot list combat logs: {e}"))?;
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        files.retain(|path| game_log_started(path).is_some());
        // File names carry the start time, so name order is time order
        files.sort();
        let keep = if latest_only { 1 } else { MAX_SCAN_FILES };
        let newest = files.split_off(files.len().saturating_sub(keep));
        Ok::<_, String>(scan_logs(&newest, &catalogue.trees))
    })
    .await
    .map_err(|e| e.to_string())??;
    let scan = update_state(|state| {
        if !latest_only {
            state.scanned_at = Some(chrono::Local::now().format("%Y-%m-%d %H:%M").to_string());
            state.scanned_files = read;
        }
        Ok(state.merge_evidence(read, found))
    })?;
    if scan.rows > 0 {
        let _ = service.reload_effect_definitions().await;
    }
    Ok(scan)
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
        let from = run_moves(catalogue, bundled, user, state, wanted)?;
        Ok(names(&from, &user.apply(bundled)))
    })?;
    let _ = service.reload_effect_definitions().await;
    Ok(moved)
}

/// Ids of the effects the planned moves switched off
fn run_moves(
    catalogue: &Catalogue,
    bundled: &DefinitionSet,
    user: &mut UserEffects,
    state: &mut CatalogueState,
    wanted: impl Fn(&Move) -> bool,
) -> Result<Vec<String>, String> {
    let mut moves = plan_moves(catalogue, bundled, &user.apply(bundled), user);
    moves.retain(wanted);
    let moved = moves.iter().map(|m| run_move(m, bundled, user, state));
    Ok(moved.collect::<Result<Vec<_>, _>>()?.concat())
}

fn run_move(
    m: &Move,
    bundled: &DefinitionSet,
    user: &mut UserEffects,
    state: &mut CatalogueState,
) -> Result<Vec<String>, String> {
    let record = apply_move(m, bundled, user).map_err(|e| e.to_string())?;
    let from = record.from.clone();
    state.kept.retain(|id| !from.contains(id));
    state.moved.push(record);
    Ok(from)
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
        undo.iter()
            .try_for_each(|record| undo_move(record, bundled, user))
            .map_err(|e| e.to_string())
    })?;
    let _ = service.reload_effect_definitions().await;
    Ok(())
}

/// Keep these effects as they are: they are no longer offered for a move
#[tauri::command]
pub async fn keep_effects(app_handle: AppHandle, ids: Vec<String>) -> Result<(), String> {
    let (bundled, user) = load_effects(&app_handle)?;
    let mut moves = plan_moves(load_catalogue(&app_handle), &bundled, &user.apply(&bundled), &user);
    moves.retain(|m| m.from.iter().any(|id| ids.contains(id)));
    update_state(|state| {
        state.kept.extend(moves.into_iter().flat_map(|m| m.from));
        Ok(())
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
    let mut moved = Vec::new();
    match choice {
        OverlapChoice::Catalogue => {
            moved = run_moves(catalogue, bundled, user, state, |m| m.to.contains_key(effect_id))?;
            // The plan prefers another entry for the same effect: replace yours with just this one
            let merged = user.apply(bundled);
            let from: Vec<String> = merged.enabled().filter(is_mine).map(|o| o.id.clone()).collect();
            if let Some(look) = from.first().cloned() {
                let m = Move {
                    to: [(effect_id.to_string(), look)].into(),
                    from,
                    notes: Vec::new(),
                };
                moved.extend(run_move(&m, bundled, user, state)?);
            }
        }
        OverlapChoice::Mine => {
            if let Some(i) = state.moved.iter().position(|r| r.to.contains_key(effect_id)) {
                undo_move(&state.moved.remove(i), bundled, user).map_err(|e| e.to_string())?;
            }
        }
        OverlapChoice::Both => {}
    }
    let merged = user.apply(bundled);
    let mut set = |def: &EffectDefinition, on| set_enabled(def, on, bundled, user).map_err(|e| e.to_string());
    if let Some(now) = merged.get(effect_id) {
        set(now, choice != OverlapChoice::Mine)?;
    }
    let mine: Vec<&EffectDefinition> = merged.iter().filter(is_mine).collect();
    // Leave alone what is off on purpose, unless nothing would be on
    if choice != OverlapChoice::Catalogue && !mine.iter().any(|o| o.enabled) {
        mine.iter().try_for_each(|effect| set(effect, true))?;
    }
    if choice == OverlapChoice::Mine {
        state.kept.extend(mine.iter().map(|o| o.id.clone()));
    }
    Ok(names(&moved, &merged))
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
            .unwrap()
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
