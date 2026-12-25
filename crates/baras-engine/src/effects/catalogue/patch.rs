//! Talent patches on the tracker's set. A patched effect is split: the discipline gets its
//! own copy (`{id}@{Discipline}`), the original keeps every other discipline.

use std::collections::HashMap;

use super::{Catalogue, CatalogueMeta, CatalogueState, Talent, TalentPatch, TalentTree, resolve_tree};
use crate::effects::{DefinitionSet, EffectDefinition, UserEffects};
use crate::game_data::Discipline;

type Patches<'a> = [(&'a Talent, &'a TalentPatch)];

/// Patches of the tree's taken talents, by effect id
pub fn taken_patches<'a>(
    tree: &'a TalentTree,
    state: &CatalogueState,
) -> HashMap<&'a str, Vec<(&'a Talent, &'a TalentPatch)>> {
    let mut out: HashMap<_, Vec<_>> = HashMap::new();
    for r in resolve_tree(tree, state).into_iter().filter(|r| r.taken) {
        for p in &r.talent.modifies {
            out.entry(p.effect.as_str()).or_default().push((r.talent, p));
        }
    }
    out
}

/// The tracker's set: `set` with the taken talents' patches applied. A duration the user set
/// is left alone, disabled effects are not split.
pub fn apply_talents(
    set: &DefinitionSet,
    catalogue: &Catalogue,
    state: &CatalogueState,
    user: &UserEffects,
) -> DefinitionSet {
    let trees = catalogue.trees.iter();
    let patches: Vec<_> = trees.map(|t| (t.discipline, taken_patches(t, state))).collect();
    let mut out = Vec::with_capacity(set.len());
    for def in set.iter() {
        let copy = |(d, patches): &(Discipline, HashMap<_, Vec<_>>)| {
            let patches = patches
                .get(def.id.as_str())
                .filter(|_| def.enabled && def.matches_discipline(Some(d)))?;
            Some(EffectDefinition {
                id: format!("{}@{d:?}", def.id),
                disciplines: vec![*d],
                duration_secs: Some(patched_duration(def, patches, user)?),
                ..def.clone()
            })
        };
        let copies: Vec<_> = patches.iter().filter_map(copy).collect();
        let mut rest = def.clone();
        if !copies.is_empty() {
            if rest.disciplines.is_empty() {
                rest.disciplines = Discipline::all().to_vec();
            }
            rest.disciplines
                .retain(|d| !copies.iter().any(|c| c.disciplines[0] == *d));
        }
        if copies.is_empty() || !rest.disciplines.is_empty() {
            out.push(rest);
        }
        out.extend(copies);
    }
    let mut result = DefinitionSet::new();
    result.add_definitions(out, false);
    result
}

/// `None` when the talents change nothing: an aura without a duration does not gain one
pub fn patched_duration(def: &EffectDefinition, patches: &Patches, user: &UserEffects) -> Option<f32> {
    let base = def.duration_secs?;
    let patched = patches
        .iter()
        .fold(base, |secs, (_, p)| (secs + p.add.duration_secs).max(0.0));
    (patched != base && !user.overridden_keys(&def.id).iter().any(|k| k == "duration_secs")).then_some(patched)
}

/// Stacks after the patches; a missing count means one
pub fn patched_stacks(meta: &CatalogueMeta, patches: &Patches) -> Option<i64> {
    let added = patches
        .iter()
        .map(|(_, p)| p.add.catalogue.max_stacks)
        .filter(|n| *n != 0);
    added.fold(meta.max_stacks, |stacks, n| Some((stacks.unwrap_or(1) + n).max(0)))
}
