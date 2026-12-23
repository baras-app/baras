//! Talent patches on the tracker's set. A patched effect is split: the discipline gets its
//! own copy (`{id}@{Discipline}`), the original keeps every other discipline.

use std::collections::HashMap;

use toml::{Table, Value};

use super::{Catalogue, CatalogueMeta, CatalogueState, TalentPatch, resolve_tree};
use crate::effects::{DefinitionSet, EffectDefinition, UserEffects};
use crate::game_data::Discipline;

const META_KEY: &str = "catalogue";

type PerDiscipline<'a> = Vec<(Discipline, Vec<&'a TalentPatch>)>;

/// Patches of every taken talent, by effect id then discipline (tree order)
fn taken_patches<'a>(catalogue: &'a Catalogue, state: &CatalogueState) -> HashMap<&'a str, PerDiscipline<'a>> {
    let mut out: HashMap<&str, PerDiscipline> = HashMap::new();
    for tree in catalogue
        .trees
        .iter()
        .filter(|t| t.talents.iter().any(|t| !t.modifies.is_empty()))
    {
        for r in resolve_tree(tree, state).into_iter().filter(|r| r.taken) {
            let Some(talent) = tree.talent(&r.id) else { continue };
            for p in &talent.modifies {
                let per = out.entry(p.effect.as_str()).or_default();
                match per.iter_mut().find(|(d, _)| *d == tree.discipline) {
                    Some((_, list)) => list.push(p),
                    None => per.push((tree.discipline, vec![p])),
                }
            }
        }
    }
    out
}

/// The tracker's set: `set` with the taken talents' patches applied. Keys the user
/// overrode are left alone, disabled effects are not split. Returned as is when no
/// enabled effect is patched.
pub fn apply_talents(
    set: DefinitionSet,
    catalogue: &Catalogue,
    state: &CatalogueState,
    user: &UserEffects,
) -> DefinitionSet {
    let patches = taken_patches(catalogue, state);
    if !set.enabled().any(|d| patches.contains_key(d.id.as_str())) {
        return set;
    }
    let mut out = Vec::with_capacity(set.len());
    for def in set.iter() {
        let Some(per) = patches.get(def.id.as_str()).filter(|_| def.enabled) else {
            out.push(def.clone());
            continue;
        };
        let pinned = user.overridden_keys(&def.id);
        let mut copies = Vec::new();
        for (d, list) in per {
            if !def.disciplines.is_empty() && !def.disciplines.contains(d) {
                continue;
            }
            if let Some(mut copy) = patch_definition(def, list, &pinned) {
                copy.id = format!("{}@{d:?}", def.id);
                copy.disciplines = vec![*d];
                copies.push(copy);
            }
        }
        if copies.is_empty() {
            out.push(def.clone());
            continue;
        }
        let split: Vec<Discipline> = copies.iter().flat_map(|c| c.disciplines.clone()).collect();
        let mut rest = def.clone();
        if rest.disciplines.is_empty() {
            rest.disciplines = Discipline::all().to_vec();
        }
        rest.disciplines.retain(|d| !split.contains(d));
        if !rest.disciplines.is_empty() {
            out.push(rest);
        }
        out.extend(copies);
    }
    let mut result = DefinitionSet::new();
    let dupes = result.add_definitions(out, false);
    if !dupes.is_empty() {
        tracing::warn!(?dupes, "Talent patches produced duplicate effect ids");
    }
    result
}

/// `def` with the patches applied (keys in `pinned` left alone), `None` when no definition key changes
pub fn patch_definition(
    def: &EffectDefinition,
    patches: &[&TalentPatch],
    pinned: &[String],
) -> Option<EffectDefinition> {
    let base = Table::try_from(def).ok()?;
    let mut table = base.clone();
    for p in patches {
        for (k, v) in p.set.iter().filter(|(k, _)| *k != META_KEY && !pinned.contains(k)) {
            set_deep(&mut table, k, v);
        }
        for (k, v) in p.add.iter().filter(|(k, _)| *k != META_KEY && !pinned.contains(k)) {
            add_deep(&mut table, k, v);
        }
    }
    if table == base {
        return None;
    }
    Value::Table(table)
        .try_into()
        .inspect_err(|e| tracing::warn!(id = def.id, error = %e, "Talent patch left an invalid effect"))
        .ok()
}

/// Catalogue facts with the patches' `catalogue` sub-tables applied (for display)
pub fn patched_meta(meta: &CatalogueMeta, patches: &[&TalentPatch]) -> CatalogueMeta {
    if !patches
        .iter()
        .any(|p| p.set.contains_key(META_KEY) || p.add.contains_key(META_KEY))
    {
        return meta.clone();
    }
    let Ok(mut table) = Table::try_from(meta) else {
        return meta.clone();
    };
    for p in patches {
        if let Some(Value::Table(sub)) = p.set.get(META_KEY) {
            sub.iter().for_each(|(k, v)| set_deep(&mut table, k, v));
        }
        if let Some(Value::Table(sub)) = p.add.get(META_KEY) {
            sub.iter().for_each(|(k, v)| add_deep(&mut table, k, v));
        }
    }
    Value::Table(table).try_into().unwrap_or_else(|_| meta.clone())
}

fn set_deep(table: &mut Table, key: &str, value: &Value) {
    match (table.get_mut(key), value) {
        (Some(Value::Table(base)), Value::Table(sub)) => sub.iter().for_each(|(k, v)| set_deep(base, k, v)),
        _ => {
            table.insert(key.to_string(), value.clone());
        }
    }
}

/// Numbers add (never below zero); missing keys stay missing, so an aura without a
/// duration does not gain one. A missing stack or charge count means one.
fn add_deep(table: &mut Table, key: &str, value: &Value) {
    let sum = match (table.get_mut(key), value) {
        (Some(Value::Table(base)), Value::Table(sub)) => {
            sub.iter().for_each(|(k, v)| add_deep(base, k, v));
            return;
        }
        (Some(Value::Integer(a)), Value::Integer(b)) => Value::Integer((*a + b).max(0)),
        (Some(Value::Integer(a)), Value::Float(b)) => Value::Float((*a as f64 + b).max(0.0)),
        (Some(Value::Float(a)), Value::Integer(b)) => Value::Float((*a + *b as f64).max(0.0)),
        (Some(Value::Float(a)), Value::Float(b)) => Value::Float((*a + b).max(0.0)),
        (None, Value::Integer(b)) if is_meta_count(key) => Value::Integer((1 + b).max(0)),
        _ => return,
    };
    table.insert(key.to_string(), sum);
}

fn is_meta_count(key: &str) -> bool {
    matches!(key, "max_stacks" | "charges")
}
