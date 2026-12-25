//! Moving effects people already track over to the catalogue. The entry brings the mechanics
//! (trigger, refresh rules, disciplines), the old effect its look, sounds and alerts. Old
//! effects are only switched off, so every move can be undone.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use super::overlap::scope;
use super::{Catalogue, same_effect, trigger_ids};
use crate::dsl::{DslError, EntityFilter};
use crate::effects::{DefinitionSet, EffectDefinition, UserEffects, eq_ignoring_toggles};
use crate::game_data::Discipline;

/// Effects that share catalogue entries move together: Imperial and Republic built-ins often
/// map to one entry, and one effect to an entry per discipline
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Move {
    /// Enabled effects the entries replace
    pub from: Vec<String>,
    /// Entry → the effect it takes its settings from
    pub to: BTreeMap<String, String>,
    /// What would not carry over; empty = safe to move unseen
    pub notes: Vec<String>,
}

/// A done move
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoveRecord {
    pub from: Vec<String>,
    /// Entries the move turned on → the effect they took their settings from
    pub to: BTreeMap<String, String>,
}

impl MoveRecord {
    /// An app update can merge or remove built-ins
    pub fn can_undo(&self, merged: &DefinitionSet) -> bool {
        self.from.iter().any(|id| merged.get(id).is_some())
    }
}

/// Mechanics keys an entry decides (ids, scope, disciplines and duration are checked apart)
const MECHANICS: [&str; 11] = [
    "ignore_effect_removed",
    "refresh_abilities",
    "is_aoe_refresh",
    "aoe_refresh_immediate",
    "is_refreshed_on_modify",
    "default_charges",
    "single_instance_per_target",
    "ignore_refreshes",
    "refresh_scope",
    "source_disciplines",
    "target_disciplines",
];

/// An existing effect and what the user did to it
struct Old<'a> {
    def: &'a EffectDefinition,
    /// Keys changed from the built-in; `None` for the user's own effects
    changed: Option<Vec<String>>,
    /// Differs from the built-in beyond its toggles, or is the user's own
    edited: bool,
}

impl<'a> Old<'a> {
    fn new(def: &'a EffectDefinition, bundled: &DefinitionSet, user: &UserEffects) -> Self {
        let base = bundled.get(&def.id);
        Self {
            def,
            changed: base.map(|_| user.overridden_keys(&def.id)),
            edited: base.is_none_or(|b| !eq_ignoring_toggles(def, b)),
        }
    }

    fn sets(&self, key: &str) -> bool {
        self.changed.as_ref().is_none_or(|keys| keys.iter().any(|k| k == key))
    }

    /// Settings besides the mechanics that are the user's own
    fn own_look(&self) -> Vec<String> {
        const NOT_LOOK: [&str; 9] = [
            "id",
            "name",
            "display_text",
            "enabled",
            "trigger",
            "disciplines",
            "modifiers",
            "duration_secs",
            "is_affected_by_alacrity",
        ];
        let keys = self.changed.clone();
        let mut keys = keys.unwrap_or_else(|| effect_table(self.def).keys().cloned().collect());
        keys.retain(|k| !NOT_LOOK.contains(&k.as_str()) && !MECHANICS.contains(&k.as_str()));
        keys
    }
}

/// `entry` turned on with the settings of the effect it replaces
pub fn adopt(
    entry: &EffectDefinition,
    old: &EffectDefinition,
    bundled: &DefinitionSet,
    user: &UserEffects,
) -> EffectDefinition {
    adopt_from(entry, &Old::new(old, bundled, user))
}

fn adopt_from(entry: &EffectDefinition, old: &Old) -> EffectDefinition {
    let from = old.def.clone();
    let shown = |d: &EffectDefinition| d.display_text.clone().unwrap_or_else(|| d.name.clone());
    // Built-in names and icons are per faction, the entry covers both: only the user's own move
    let own_text = old.sets("display_text") || old.sets("name");
    EffectDefinition {
        // The entry's mechanics
        id: entry.id.clone(),
        name: entry.name.clone(),
        trigger: entry.trigger.clone(),
        ignore_effect_removed: entry.ignore_effect_removed,
        refresh_abilities: entry.refresh_abilities.clone(),
        is_aoe_refresh: entry.is_aoe_refresh,
        aoe_refresh_immediate: entry.aoe_refresh_immediate,
        is_refreshed_on_modify: entry.is_refreshed_on_modify,
        default_charges: entry.default_charges,
        single_instance_per_target: entry.single_instance_per_target,
        is_affected_by_alacrity: entry.is_affected_by_alacrity,
        disciplines: entry.disciplines.clone(),
        source_disciplines: entry.source_disciplines.clone(),
        target_disciplines: entry.target_disciplines.clone(),
        ignore_refreshes: entry.ignore_refreshes,
        refresh_scope: entry.refresh_scope,
        modifiers: entry.modifiers.clone(),
        // Left to the entry unless the user set it, so talents keep adjusting it
        duration_secs: match old.sets("duration_secs") {
            true => from.duration_secs,
            false => entry.duration_secs,
        },
        display_text: match own_text && shown(old.def) != shown(entry) {
            true => Some(shown(old.def)),
            false => entry.display_text.clone(),
        },
        icon_ability_id: from
            .icon_ability_id
            .filter(|_| old.sets("icon_ability_id"))
            .or(entry.icon_ability_id),
        enabled: true,
        ..from
    }
}

/// The ability of a refresh rule, written plain or as `{ ability = .., .. }`
fn refresh_selector(v: &Value) -> &Value {
    v.get("ability").unwrap_or(v)
}

fn effect_table(def: &EffectDefinition) -> Table {
    Table::try_from(def).unwrap_or_default()
}

/// Everything `wide` matches, `narrow` matches too, as far as the filters show
fn covers(narrow: &EntityFilter, wide: &EntityFilter) -> bool {
    use EntityFilter::*;
    narrow == wide
        || matches!(narrow, Any)
        || matches!(
            (narrow, wide),
            (AnyPlayer, LocalPlayer | OtherPlayers | AnyFriendlyPlayer)
        )
}

/// What the user would lose or see change when `entry` takes over from `old`
fn differences(old: &Old, entry: &EffectDefinition, curated: bool) -> Vec<String> {
    let mut out = Vec::new();
    let name = &old.def.name;
    if let (Some(theirs), Some(ours)) = (scope(old.def), scope(entry))
        && theirs.iter().zip(ours).any(|(t, o)| !covers(o, t))
    {
        out.push(format!(
            "{name} also tracks this from or on others: {} on {}, the catalogue {} on {}",
            theirs[0].label(),
            theirs[1].label(),
            ours[0].label(),
            ours[1].label()
        ));
    }
    if !old.sets("duration_secs") && old.def.duration_secs != entry.duration_secs {
        let secs = |d: Option<f32>| d.map_or("no duration".to_string(), |s| format!("{s} s"));
        out.push(format!(
            "{name} goes from {} to {} ({})",
            secs(old.def.duration_secs),
            secs(entry.duration_secs),
            entry
                .disciplines
                .iter()
                .map(|d| d.name())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    // An untouched built-in and a hand-made entry come from the same author
    if !old.edited && curated {
        return out;
    }
    let (theirs, ours) = (effect_table(old.def), effect_table(entry));
    let mut lost: Vec<&str> = MECHANICS
        .into_iter()
        .filter(|k| old.sets(k) || !old.edited)
        .filter(|k| theirs.get(*k) != ours.get(*k))
        .filter(|k| match (theirs.get(*k), ours.get(*k)) {
            // What the entry adds is no loss. Refresh conditions are the entry's to decide: files
            // from older versions list the same abilities without them
            (None, _) => false,
            (Some(Value::Array(t)), Some(Value::Array(o))) => {
                let known: Vec<_> = o.iter().map(refresh_selector).collect();
                t.iter().any(|v| !known.contains(&refresh_selector(v)))
            }
            _ => true,
        })
        .collect();
    let extra_filter = |t: &Table| {
        let trigger = t.get("trigger").and_then(Value::as_table);
        trigger.is_some_and(|t| t.contains_key("position") || t.contains_key("mitigation"))
    };
    if extra_filter(&theirs) && !extra_filter(&ours) {
        lost.push("trigger");
    }
    if old.sets("modifiers") && !old.def.modifiers.is_empty() && theirs.get("modifiers") != ours.get("modifiers") {
        lost.push("modifiers");
    }
    if !lost.is_empty() {
        out.push(format!(
            "{name} has its own rules that do not carry over: {}",
            lost.join(", ").replace('_', " ")
        ));
    }
    out
}

/// Whether the entries see every id of `old` on every discipline it is for
fn fully_covered(old: &EffectDefinition, entries: &[&EffectDefinition]) -> bool {
    let Some((_, ids)) = trigger_ids(old) else { return false };
    let selectors = effect_table(old)
        .get("trigger")
        .and_then(|t| t.get("effects").or_else(|| t.get("abilities")))
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if selectors > ids.len() {
        return false; // matched by name
    }
    let own = scope(old).is_some_and(|[source, _]| *source == EntityFilter::LocalPlayer);
    let wanted: &[Discipline] = match old.disciplines.is_empty() {
        true if own => &[], // the entry lists everyone who has the ability
        true => Discipline::all(),
        false => &old.disciplines,
    };
    ids.iter().all(|id| {
        let having: Vec<_> = entries
            .iter()
            .filter(|e| trigger_ids(e).is_some_and(|(_, ids)| ids.contains(id)))
            .collect();
        !having.is_empty() && wanted.iter().all(|d| having.iter().any(|e| e.disciplines.contains(d)))
    })
}

/// Entries for `old`, one per discipline and id: hand-made ones first, then the most specific
fn entries_for<'a>(catalogue: &'a Catalogue, old: &EffectDefinition) -> Vec<&'a EffectDefinition> {
    let mut found: Vec<&EffectDefinition> = catalogue.effects.iter().filter(|e| same_effect(e, old)).collect();
    found.sort_by_key(|e| {
        (
            catalogue.meta[&e.id].source != "curated",
            e.disciplines.len(),
            e.id.as_str(),
        )
    });
    let ids = trigger_ids(old).map(|(_, ids)| ids).unwrap_or_default();
    let mut seen: HashSet<(Discipline, u64)> = HashSet::new();
    found.retain(|e| {
        let shared: Vec<u64> = trigger_ids(e)
            .into_iter()
            .flat_map(|(_, theirs)| theirs)
            .filter(|id| ids.contains(id))
            .collect();
        let for_old = |d: &&Discipline| old.disciplines.is_empty() || old.disciplines.contains(d);
        // Not `any`: every pair has to be marked
        e.disciplines
            .iter()
            .filter(for_old)
            .flat_map(|d| shared.iter().map(|id| (*d, *id)))
            .filter(|pair| seen.insert(*pair))
            .count()
            > 0
    });
    found
}

/// Every enabled effect the catalogue has too, grouped into moves
pub fn plan_moves(
    catalogue: &Catalogue,
    bundled: &DefinitionSet,
    merged: &DefinitionSet,
    user: &UserEffects,
) -> Vec<Move> {
    type Group<'a> = Vec<(Old<'a>, Vec<&'a EffectDefinition>)>;
    let mut olds: Vec<&EffectDefinition> = merged.enabled().filter(|d| !catalogue.contains(&d.id)).collect();
    olds.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));

    let mut groups: Vec<Group> = Vec::new();
    for def in olds {
        let entries = entries_for(catalogue, def);
        if entries.is_empty() {
            continue;
        }
        let shares = |g: &Group| {
            g.iter()
                .any(|(_, es)| es.iter().any(|e| entries.iter().any(|x| x.id == e.id)))
        };
        let (joined, mut rest): (Vec<_>, Vec<_>) = groups.into_iter().partition(shares);
        let mut group: Group = joined.into_iter().flatten().collect();
        group.push((Old::new(def, bundled, user), entries));
        rest.push(group);
        groups = rest;
    }

    let mut moves: Vec<Move> = groups
        .into_iter()
        .map(|mut group| {
            // The user's own effect decides the look, then the one they styled most
            group.sort_by_key(|(old, _)| std::cmp::Reverse((old.changed.is_none(), old.own_look().len())));
            let mut m = Move::default();
            let mut notes = BTreeSet::new();
            for (old, entries) in &group {
                m.from.push(old.def.id.clone());
                if !fully_covered(old.def, entries) {
                    notes.insert(format!("The catalogue covers only part of {}", old.def.name));
                }
                for e in entries {
                    notes.extend(differences(old, e, catalogue.meta[&e.id].source == "curated"));
                    let look = m.to.entry(e.id.clone()).or_insert_with(|| old.def.id.clone());
                    let Some(first) = merged.get(look).filter(|o| o.id != old.def.id) else {
                        continue;
                    };
                    let (a, b) = (effect_table(first), effect_table(old.def));
                    if same_effect(first, old.def) {
                        notes.insert(format!(
                            "{} and {} already track the same thing: they become one, set up like {}",
                            first.name, old.def.name, first.name
                        ));
                    } else if old.own_look().iter().any(|k| a.get(k) != b.get(k)) {
                        notes.insert(format!(
                            "{} and {} look or sound different: {} decides",
                            first.name, old.def.name, first.name
                        ));
                    }
                }
            }
            m.notes = notes.into_iter().collect();
            m
        })
        .collect();
    moves.sort_by(|a, b| a.from.cmp(&b.from));
    moves
}

/// Turn the entries on with the old settings and the old effects off. Entries that are on
/// already keep what the user made of them.
pub fn apply_move(m: &Move, bundled: &DefinitionSet, user: &mut UserEffects) -> Result<MoveRecord, DslError> {
    let merged = user.apply(bundled);
    let mut record = MoveRecord {
        from: Vec::new(),
        to: BTreeMap::new(),
    };
    for (id, look) in &m.to {
        let (Some(entry), Some(old)) = (bundled.get(id), merged.get(look)) else {
            continue;
        };
        if merged.get(id).is_some_and(|e| e.enabled) {
            continue;
        }
        let new = adopt(entry, old, bundled, user);
        user.upsert(&new, Some(entry))?;
        record.to.insert(id.clone(), look.clone());
    }
    for id in &m.from {
        if let Some(old) = merged.get(id).filter(|o| o.enabled) {
            set_enabled(old, false, bundled, user)?;
            record.from.push(id.clone());
        }
    }
    Ok(record)
}

/// The old effects back on, the entries off. An entry changed since the move keeps its
/// changes for the next time it is turned on. With no old effect left the entries stay on.
pub fn undo_move(record: &MoveRecord, bundled: &DefinitionSet, user: &mut UserEffects) -> Result<(), DslError> {
    let merged = user.apply(bundled);
    if !record.can_undo(&merged) {
        return Ok(());
    }
    for (id, look) in &record.to {
        let (Some(entry), Some(now)) = (bundled.get(id), merged.get(id)) else {
            continue;
        };
        let untouched = merged
            .get(look)
            .is_some_and(|old| eq_ignoring_toggles(&adopt(entry, old, bundled, user), now));
        if untouched {
            user.remove(id);
        } else {
            set_enabled(now, false, bundled, user)?;
        }
    }
    for id in &record.from {
        if let Some(old) = merged.get(id) {
            set_enabled(old, true, bundled, user)?;
        }
    }
    Ok(())
}

fn set_enabled(
    def: &EffectDefinition,
    on: bool,
    bundled: &DefinitionSet,
    user: &mut UserEffects,
) -> Result<(), DslError> {
    let mut def = def.clone();
    def.enabled = on;
    user.upsert(&def, bundled.get(&def.id))
}
