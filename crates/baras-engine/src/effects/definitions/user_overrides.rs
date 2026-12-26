//! User effect overrides (`definitions/effects.toml`).
//! An entry whose `id` matches a bundled effect stores only the top-level keys
//! that differ from bundled (each replaces the bundled value whole), plus
//! `reset = [..]` for bundled keys the user cleared. Any other entry is a full
//! custom definition. Older files are migrated on load: v1 held full copies, v2 changed bundled effects in place,
//! which v3 does only for what the player changes from then on.
//! People edit this file by hand: one that cannot be read is an error and stays as it is, never an empty set.

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use toml::{Table, Value};

use super::{
    DefinitionConfig, DefinitionSet, EFFECTS_DSL_VERSION, EffectDefinition, old_alerts, parse_effect_definitions,
};
use crate::dsl::rules::refuse_bad_effects;
use crate::dsl::{DslError, first_version};
use crate::patch::{self, RESET_KEY};

/// Layout of this file, apart from the language its entries are written in
pub(crate) const FILE_VERSION: u32 = 3;
/// The first with entries that hold only what differs
const SPARSE_VERSION: u32 = 2;
pub(crate) const FILE_NAME: &str = "effects.toml";

#[derive(Debug, Error)]
pub enum UserEffectsError {
    #[error("could not read or write {0}: {1}")]
    Io(PathBuf, #[source] std::io::Error),
    #[error("{0} has a mistake. It is left as it is, and your effects in it are not used until it is fixed: {1}")]
    Parse(PathBuf, #[source] toml::de::Error),
    #[error("{0} was saved by a newer version of BARAS (format {1}); update to edit it")]
    Newer(PathBuf, u32),
    #[error("serialization error")]
    Serialize(#[from] toml::ser::Error),
}

/// Saving writes only these fields: `[[effects]]` must not read as an empty file
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct UserEffectsFile {
    #[serde(default)]
    version: u32,
    #[serde(default = "first_version")]
    dsl_version: u32,
    #[serde(default, rename = "effect")]
    entries: Vec<Table>,
}

#[derive(Deserialize)]
struct FileVersions {
    #[serde(default)]
    version: u32,
    #[serde(default = "first_version")]
    dsl_version: u32,
}

/// The version that is too new and the one supported. Read on its own: a newer file may not parse as this
/// version's shape
pub(crate) fn newer(content: &str) -> Option<(u32, u32)> {
    let file = toml::from_str::<FileVersions>(content).ok()?;
    [(file.version, FILE_VERSION), (file.dsl_version, EFFECTS_DSL_VERSION)]
        .into_iter()
        .find(|(version, supported)| version > supported)
}

/// With its text. None when there is no file yet
fn read_file(path: &Path) -> Result<Option<(String, UserEffectsFile)>, UserEffectsError> {
    let content = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(UserEffectsError::Io(path.to_path_buf(), e)),
    };
    if let Some((version, _)) = newer(&content) {
        return Err(UserEffectsError::Newer(path.to_path_buf(), version));
    }
    match toml::from_str(&content) {
        Ok(file) => Ok(Some((content, file))),
        Err(e) => Err(UserEffectsError::Parse(path.to_path_buf(), e)),
    }
}

/// A file in an older layout, as it was
struct OldFile {
    version: u32,
    content: String,
    entries: Vec<Table>,
}

impl OldFile {
    /// Next to it. A copy from before is never replaced
    fn back_up(&self, path: &Path) -> Result<(), UserEffectsError> {
        let version = self.version.max(1);
        let mut backup = path.with_extension(format!("toml.v{version}.bak"));
        let mut n = 1;
        loop {
            match std::fs::read(&backup) {
                Ok(kept) if kept == self.content.as_bytes() => return Ok(()),
                Ok(_) => {
                    n += 1;
                    backup = path.with_extension(format!("toml.v{version}.{n}.bak"));
                }
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    return crate::atomic_write::write_atomic(&backup, self.content.as_bytes())
                        .map_err(|e| UserEffectsError::Io(backup, e));
                }
                Err(e) => return Err(UserEffectsError::Io(backup, e)),
            }
        }
    }
}

/// An entry as it would load
pub(crate) struct Preview {
    pub id: String,
    /// Fields of the bundled effect it changes or clears
    pub changes: Vec<String>,
    pub effect: Result<EffectDefinition, toml::de::Error>,
}

/// Reads the file without migrating or writing it
pub(crate) fn preview(content: &str, bundled: &DefinitionSet) -> Result<Vec<Preview>, toml::de::Error> {
    let file: UserEffectsFile = toml::from_str(content)?;
    let preview = |entry: &Table| {
        let id = entry_id(entry).unwrap_or_default().to_string();
        let base = overridden(entry, bundled);
        let changed = entry.keys().filter(|k| *k != "id" && *k != RESET_KEY).cloned();
        let cleared = entry.get(RESET_KEY).and_then(Value::as_array).into_iter().flatten();
        let changes = match base {
            Some(_) => changed
                .chain(cleared.filter_map(|k| Some(format!("no {}", k.as_str()?))))
                .collect(),
            None => Vec::new(),
        };
        Preview {
            effect: merge(entry, base),
            id,
            changes,
        }
    };
    Ok(file.entries.iter().map(preview).collect())
}

#[derive(Debug, Clone, Default)]
pub struct UserEffects {
    entries: Vec<Table>,
    /// The migration is still to come: saved in the layout it has
    old_version: Option<u32>,
}

impl UserEffects {
    /// Migrates an older file on disk, after a copy of it
    pub fn load(path: &Path, bundled: &DefinitionSet) -> Result<Self, UserEffectsError> {
        let (user, old) = Self::open(path, bundled)?;
        let Some(old) = old else {
            return Ok(user);
        };
        match old.back_up(path).and_then(|()| user.save(path)) {
            Ok(()) => {
                tracing::info!(from = old.version, count = user.entries.len(), "Migrated user effects");
                Ok(user)
            }
            // Its entries work as they are
            Err(e) if old.version >= SPARSE_VERSION => {
                tracing::warn!(error = %e, "Could not migrate the user effects, going on with the file as it is");
                Ok(Self::not_migrated(old.version, old.entries))
            }
            Err(e) => Err(e),
        }
    }

    /// As [`Self::load`], and writes nothing
    pub fn read(path: &Path, bundled: &DefinitionSet) -> Result<Self, UserEffectsError> {
        Ok(Self::open(path, bundled)?.0)
    }

    /// With the file as it was, when it has to be written anew
    fn open(path: &Path, bundled: &DefinitionSet) -> Result<(Self, Option<OldFile>), UserEffectsError> {
        let Some((content, file)) = read_file(path)? else {
            return Ok((Self::default(), None));
        };
        let UserEffectsFile { version, entries, .. } = file;
        if entries.is_empty() {
            return Ok((Self::default(), None));
        }
        if version == FILE_VERSION {
            let split = (!bundled.is_partial())
                .then(|| split_taken_ids(&entries, bundled))
                .flatten();
            let Some(split) = split else {
                return Ok((Self::from_entries(entries), None));
            };
            let old = OldFile {
                version,
                content,
                entries,
            };
            return Ok((Self::from_entries(split), Some(old)));
        }
        if bundled.is_empty() || bundled.is_partial() {
            tracing::warn!("Bundled effects missing, deferring the user effects migration");
            return Ok((Self::not_migrated(version, entries), None));
        }
        let old = OldFile {
            version,
            content,
            entries: entries.clone(),
        };
        let shipped = shipped_then(bundled);
        // A hand-written file without a version holds full or sparse entries; the migration takes both
        let sparse = match version < SPARSE_VERSION {
            true => Self::migrate_v1(entries, &shipped).entries,
            false => entries,
        };
        Ok((
            Self::from_entries(split_overrides(sparse, &shipped, bundled)),
            Some(old),
        ))
    }

    fn from_entries(entries: Vec<Table>) -> Self {
        Self {
            entries,
            old_version: None,
        }
    }

    fn not_migrated(version: u32, entries: Vec<Table>) -> Self {
        Self {
            entries,
            old_version: Some(version),
        }
    }

    /// Refuses to replace a file it cannot read
    pub fn save(&self, path: &Path) -> Result<(), UserEffectsError> {
        read_file(path)?;
        if self.entries.is_empty() {
            if path.exists() {
                std::fs::remove_file(path).map_err(|e| UserEffectsError::Io(path.to_path_buf(), e))?;
            }
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| UserEffectsError::Io(path.to_path_buf(), e))?;
        }
        let file = UserEffectsFile {
            version: self.old_version.unwrap_or(FILE_VERSION),
            dsl_version: EFFECTS_DSL_VERSION,
            entries: self.entries.clone(),
        };
        let content = toml::to_string_pretty(&file)?;
        crate::atomic_write::write_atomic(path, content.as_bytes())
            .map_err(|e| UserEffectsError::Io(path.to_path_buf(), e))
    }

    fn migrate_v1(entries: Vec<Table>, bundled: &DefinitionSet) -> Self {
        let mut out = Self::default();
        for table in entries {
            let upserted = merge(&table, None)
                .map_err(DslError::from)
                .and_then(|def| out.upsert(&def, bundled.get(&def.id)));
            match upserted {
                Ok(()) => {}
                Err(e) => {
                    tracing::warn!(id = table.get("id").and_then(|id| id.as_str()), error = %e, "A user effect in the old format could not be read and is kept as it is");
                    out.entries.push(table);
                }
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.position(id).is_some()
    }

    fn position(&self, id: &str) -> Option<usize> {
        self.entries.iter().position(|t| entry_id(t) == Some(id))
    }

    pub fn upsert(&mut self, def: &EffectDefinition, bundled: Option<&EffectDefinition>) -> Result<(), DslError> {
        refuse_bad_effects(std::slice::from_ref(def))?;
        let entry = match bundled {
            Some(b) => diff(def, b),
            None => to_table(def),
        };
        match (self.position(&def.id), entry) {
            (Some(i), Some(e)) => self.entries[i] = e,
            (None, Some(e)) => self.entries.push(e),
            (Some(i), None) => {
                self.entries.remove(i);
            }
            (None, None) => {}
        }
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> bool {
        self.position(id).map(|i| self.entries.remove(i)).is_some()
    }

    pub fn resolve(&self, bundled: &DefinitionSet) -> Vec<EffectDefinition> {
        let (effects, skipped) = self.resolve_with_skipped(bundled);
        for (id, reason) in skipped {
            tracing::warn!(id, reason, "Skipping a user effect");
        }
        effects
    }

    /// The effects, and the id of every entry that gives none with the reason
    pub(crate) fn resolve_with_skipped(
        &self,
        bundled: &DefinitionSet,
    ) -> (Vec<EffectDefinition>, Vec<(String, String)>) {
        let (mut effects, mut skipped) = (Vec::new(), Vec::new());
        for entry in &self.entries {
            match resolve_entry(entry, bundled) {
                Ok(effect) => effects.push(effect),
                Err(reason) => skipped.push((entry_id(entry).unwrap_or("effect without an id").to_string(), reason)),
            }
        }
        (effects, skipped)
    }

    pub fn apply(&self, bundled: &DefinitionSet) -> DefinitionSet {
        let mut set = bundled.clone();
        set.add_definitions(self.resolve(bundled), true);
        set
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Migration from version 2
// ═══════════════════════════════════════════════════════════════════════════

/// The bundled effects of the last release with version 2, which its files hold the differences to
const SHIPPED_V2: &str = include_str!("shipped_v2.toml");

/// Bundled effects of version 2 that are part of another one since
const MERGED: [(&str, &str); 3] = [
    ("incendiary_missile", "incendiary_missile_continuous_fire"),
    ("incendiary_round", "incendiary_missile_continuous_fire"),
    ("serrated_bolt", "serrated_bolt_continuous_fire"),
];

/// Republic effects of version 2 that share an entry with their Imperial mirror since
const MIRRORED: [(&str, &str); 35] = [
    ("plasmatize", "scorch"),
    ("gut", "retractable_blade"),
    ("reactive_shield_cd", "energy_shield_cd"),
    ("reactive_shield_buff", "energy_shield_buff"),
    ("adrenaline_rush_cd", "kolto_overload_cd"),
    ("adrenaline_rush_buff", "kolto_overload_buff"),
    ("weaken_mind", "affliction"),
    ("weaken_mind_tk", "affliction_lightning"),
    ("sever_force", "creeping_terror"),
    ("force_breach", "discharge"),
    ("rejuvenate", "resurgence"),
    ("force_armor", "static_barrier"),
    ("resilience_cd", "force_shroud_cd"),
    ("resilience_buff", "force_shroud_buff"),
    ("battle_readiness_cd", "overcharge_saber_cd"),
    ("battle_readiness_buff", "overcharge_saber_buff"),
    ("vital_shot_ruff", "corrosive_dart_op"),
    ("vital_shot_scrapper", "corrosive_dart_concealment"),
    ("shrap_bomb_ruffian", "corrosive_grenade_op"),
    ("sanguinary_shot", "toxic_blast"),
    ("slow_release_medpac", "kolto_probe"),
    ("plasma_brand", "bleeding_shatter"),
    ("burning_blade", "draining_scream"),
    ("burning_purpose", "eviscerate"),
    ("focused_defense_cd", "enraged_defense_cd"),
    ("focused_defense_buff", "enraged_defense_buff"),
    ("warding_call_cd", "invincible_cd"),
    ("warding_call_buff", "invincible_buff"),
    ("vital_shot_sharpshooter", "corrosive_dart_marksman"),
    ("vital_shot_sabo", "corrosive_dart_engi"),
    ("vital_shot", "corrosive_dart"),
    ("shrap_bomb_gs", "corrosive_grenade_snipe"),
    ("shock_charge", "interrogation_probe"),
    ("incendiary_grenade", "plasma_probe"),
    ("hemmorrhaging_blast", "weakening_blast"),
];

/// The effects of an exported file. One from before version 3 is migrated as a file of the player's own
pub fn upgraded_import(config: DefinitionConfig, bundled: &DefinitionSet) -> Vec<EffectDefinition> {
    if config.version >= EFFECTS_DSL_VERSION || bundled.is_empty() || bundled.is_partial() {
        return config.effects;
    }
    let shipped = shipped_then(bundled);
    let entries = (config.effects.iter())
        .filter_map(|effect| match shipped.get(&effect.id) {
            Some(before) => diff(effect, before),
            None => to_table(effect),
        })
        .collect();
    UserEffects::from_entries(split_overrides(entries, &shipped, bundled)).resolve(bundled)
}

/// What the entries of an old file change. An id only we have now is taken as it is
fn shipped_then(bundled: &DefinitionSet) -> DefinitionSet {
    let mut set = bundled.clone();
    match parse_effect_definitions(SHIPPED_V2) {
        Ok(config) => {
            set.add_definitions(config.effects, true);
        }
        Err(e) => tracing::error!(error = %e, "Could not read the effects of the last version"),
    }
    set
}

/// Every bundled effect the player changed becomes one of their own, and the bundled one is switched off
fn split_overrides(entries: Vec<Table>, shipped: &DefinitionSet, bundled: &DefinitionSet) -> Vec<Table> {
    let mut ids: HashSet<String> = (shipped.iter().map(|e| e.id.as_str()))
        .chain(entries.iter().filter_map(entry_id))
        .map(str::to_string)
        .collect();
    let (pairs, entries) = split_pairs(entries, shipped, bundled, &mut ids);
    let merged_away = merged_away(&entries, shipped, bundled);
    // Of several entries with one id only the last counts
    let mut last: HashMap<String, usize> = HashMap::new();
    for (i, entry) in entries.iter().enumerate() {
        if let Some(id) = entry_id(entry)
            && resolve_entry(entry, shipped).is_ok()
        {
            last.insert(id.to_string(), i);
        }
    }

    let mut out = pairs;
    for (i, entry) in entries.into_iter().enumerate() {
        let counts = entry_id(&entry).is_some_and(|id| last.get(id) == Some(&i));
        let split = if counts {
            split_override(&entry, shipped, bundled, &mut ids)
        } else {
            None
        };
        match split {
            Some(split) => out.extend(split),
            None => out.push(entry),
        }
    }
    for mut effect in merged_away {
        effect.id = free_id(&effect.id, &ids);
        ids.insert(effect.id.clone());
        out.extend(to_table(&effect));
    }
    out
}

/// The player's own effects with an id we ship since get another one: theirs would hide ours, also for disciplines it is
/// not for. None = there are none
fn split_taken_ids(entries: &[Table], bundled: &DefinitionSet) -> Option<Vec<Table>> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for id in entries.iter().filter_map(entry_id) {
        *count.entry(id).or_default() += 1;
    }
    let mut ids: HashSet<String> = (bundled.iter().map(|e| e.id.as_str()))
        .chain(count.keys().copied())
        .map(str::to_string)
        .collect();
    let mut is_changed = false;
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let is_taken = entry_id(entry).is_some_and(|id| count[id] == 1 && bundled.get(id).is_some())
            && overridden(entry, bundled).is_none();
        match is_taken
            .then(|| split_override(entry, bundled, bundled, &mut ids))
            .flatten()
        {
            Some(split) => {
                is_changed = true;
                out.extend(split);
            }
            None => out.push(entry.clone()),
        }
    }
    is_changed.then_some(out)
}

/// What the player did to one half of a mirror pair does not reach the other: unless both halves have the same switches
/// and nothing else, each lives on as an effect of their own. Also returns the entries of no pair
fn split_pairs(
    entries: Vec<Table>,
    shipped: &DefinitionSet,
    bundled: &DefinitionSet,
    ids: &mut HashSet<String>,
) -> (Vec<Table>, Vec<Table>) {
    let before = UserEffects::from_entries(entries.clone()).apply(shipped);
    let (mut out, mut rest) = (Vec::new(), entries);
    for (republic, imperial) in MIRRORED {
        let is_half = |entry: &Table| entry_id(entry).is_some_and(|id| id == republic || id == imperial);
        let mut changed = rest.iter().filter(|entry| is_half(entry)).peekable();
        if changed.peek().is_none() || !changed.all(|entry| resolve_entry(entry, shipped).is_ok()) {
            continue;
        }
        let (Some(now), None) = (bundled.get(imperial), bundled.get(republic)) else {
            continue;
        };
        let halves: Vec<(&EffectDefinition, bool)> = [imperial, republic]
            .into_iter()
            .filter_map(|id| Some((before.get(id)?, eq_ignoring_toggles(before.get(id)?, shipped.get(id)?))))
            .collect();
        let [(ours, ours_same), (theirs, theirs_same)] = halves.as_slice() else {
            continue;
        };
        let same_switches = (ours.enabled, ours.audio.enabled) == (theirs.enabled, theirs.audio.enabled);
        let pair = if *ours_same && *theirs_same && same_switches {
            rolled_over(ours, now).into_iter().collect()
        } else {
            // A half the player made start on both sides stands for the other one, left as we shipped it
            let is_doubled = |half: &EffectDefinition, other: &EffectDefinition, is_same: bool| {
                is_same && other.enabled && covers(&other.trigger, &half.trigger)
            };
            let kept = [
                (ours, *ours_same, theirs, *theirs_same),
                (theirs, *theirs_same, ours, *ours_same),
            ]
            .into_iter()
            .filter(|(half, is_same, other, _)| (half.enabled || !is_same) && !is_doubled(half, other, *is_same));
            let copies: Option<Vec<Table>> = kept
                .map(|(half, _, other, other_same)| {
                    let mut own = (*half).clone();
                    // The other half is the player's too: each starts on its own side only
                    if !other_same
                        && covers(&own.trigger, &other.trigger)
                        && !covers(&other.trigger, &own.trigger)
                        && let Some(narrowed) = without(&own.trigger, &other.trigger)
                    {
                        own.trigger = narrowed;
                    }
                    own_copy(&own, bundled, ids)
                })
                .collect();
            let Some(copies) = copies else { continue };
            [switched_off(imperial)].into_iter().chain(copies).collect::<Vec<_>>()
        };
        out.extend(pair);
        rest.retain(|entry| !is_half(entry));
    }
    (out, rest)
}

/// Starts on all that `narrow` starts on, and is the same otherwise
fn covers(wide: &baras_types::Trigger, narrow: &baras_types::Trigger) -> bool {
    let (Ok(Value::Table(wide)), Ok(Value::Table(narrow))) = (Value::try_from(wide), Value::try_from(narrow)) else {
        return false;
    };
    wide.len() == narrow.len()
        && narrow.iter().all(|(key, value)| match (value, wide.get(key)) {
            (Value::Array(part), Some(Value::Array(all))) => part.iter().all(|v| all.contains(v)),
            (value, other) => other == Some(value),
        })
}

/// `wide` without what `narrow` starts on
fn without(wide: &baras_types::Trigger, narrow: &baras_types::Trigger) -> Option<baras_types::Trigger> {
    let (Ok(Value::Table(mut wide)), Ok(Value::Table(narrow))) = (Value::try_from(wide), Value::try_from(narrow))
    else {
        return None;
    };
    for (key, value) in &mut wide {
        if let (Value::Array(all), Some(Value::Array(part))) = (value, narrow.get(key)) {
            all.retain(|v| !part.contains(v));
        }
    }
    Value::Table(wide).try_into().ok()
}

/// Effects that were on with the one they are part of now switched off or changed: without them the player would lose a bar.
/// Those with an entry are not in it
fn merged_away(entries: &[Table], shipped: &DefinitionSet, bundled: &DefinitionSet) -> Vec<EffectDefinition> {
    let before = UserEffects::from_entries(entries.to_vec()).apply(shipped);
    let is_on = |id: &str| before.get(id).is_some_and(|e| e.enabled);
    let is_as_shipped =
        |id: &str| matches!((before.get(id), shipped.get(id)), (Some(a), Some(b)) if eq_ignoring_toggles(a, b));
    (MERGED.iter())
        .filter(|(part, whole)| is_on(part) && !(is_on(whole) && is_as_shipped(whole)) && bundled.get(part).is_none())
        .filter(|(part, _)| !entries.iter().any(|e| entry_id(e) == Some(part)))
        .filter_map(|(part, _)| shipped.get(part).cloned())
        .collect()
}

/// An effect of which only the switches were changed: where it was shown stays too, as we moved some since. None = it
/// is as we ship it now
fn rolled_over(effect: &EffectDefinition, now: &EffectDefinition) -> Option<Table> {
    let mut whole = now.clone();
    whole.enabled = effect.enabled;
    whole.audio.enabled = effect.audio.enabled;
    if effect.enabled {
        whole.display_targets.clone_from(&effect.display_targets);
    }
    diff(&whole, now)
}

/// What takes the entry's place. None = it stays as it is
fn split_override(
    entry: &Table,
    shipped: &DefinitionSet,
    bundled: &DefinitionSet,
    ids: &mut HashSet<String>,
) -> Option<Vec<Table>> {
    let before = shipped.get(entry_id(entry)?)?;
    let is_own = overridden(entry, shipped).is_none();
    let effect = resolve_entry(entry, shipped).ok()?;
    let now = bundled.get(&before.id);
    if is_own && now.is_none() {
        return None;
    }
    if eq_ignoring_toggles(&effect, before) {
        match now {
            Some(now) if !is_own => return Some(rolled_over(&effect, now).into_iter().collect()),
            Some(now) => return diff(&effect, now).map(|entry| vec![entry]),
            None if !effect.enabled => return Some(Vec::new()),
            None => {}
        }
    }

    let copy = own_copy(&effect, bundled, ids)?;
    let off = now.map(|now| switched_off(&now.id));
    Some(off.into_iter().chain([copy]).collect())
}

/// The effect under an id of its own
fn own_copy(effect: &EffectDefinition, bundled: &DefinitionSet, ids: &mut HashSet<String>) -> Option<Table> {
    let mut own = effect.clone();
    if own.is_duration_from_player {
        own.modifiers.retain(|m| m.trigger.is_some());
    }
    own.id = free_id(&effect.id, ids);
    let copy = to_table(&own)?;
    let is_whole = resolve_entry(&copy, bundled).is_ok_and(|read| to_table(&read).as_ref() == Some(&copy));
    if !is_whole {
        tracing::warn!(
            id = effect.id,
            "A changed effect could not be copied and is kept as it is"
        );
        return None;
    }
    ids.insert(own.id);
    Some(copy)
}

fn switched_off(id: &str) -> Table {
    Table::from_iter([
        ("id".to_string(), Value::String(id.to_string())),
        ("enabled".to_string(), Value::Boolean(false)),
        (RESET_KEY.to_string(), Value::Array(Vec::new())),
    ])
}

fn free_id(id: &str, taken: &HashSet<String>) -> String {
    let mut free = format!("{id}_custom");
    let mut n = 1;
    while taken.contains(&free) {
        n += 1;
        free = format!("{id}_custom_{n}");
    }
    free
}

// ═══════════════════════════════════════════════════════════════════════════
// Diff / merge
// ═══════════════════════════════════════════════════════════════════════════

fn entry_id(t: &Table) -> Option<&str> {
    t.get("id").and_then(Value::as_str)
}

/// The bundled effect an entry changes. The app writes `reset` into every override: a whole effect without it is the
/// player's own, whose id we ship only since, and theirs is the one used
fn overridden<'a>(entry: &Table, bundled: &'a DefinitionSet) -> Option<&'a EffectDefinition> {
    let shipped = bundled.get(entry_id(entry)?)?;
    (entry.contains_key(RESET_KEY) || merge(entry, None).is_err()).then_some(shipped)
}

fn resolve_entry(entry: &Table, bundled: &DefinitionSet) -> Result<EffectDefinition, String> {
    let base = overridden(entry, bundled);
    if base.is_none() && entry.contains_key(RESET_KEY) {
        return Err("it changes a bundled effect that does not exist".to_string());
    }
    let effect = merge(entry, base).map_err(|e| e.message().to_string())?;
    refuse_bad_effects(std::slice::from_ref(&effect)).map_err(|e| e.to_string())?;
    Ok(effect)
}

fn to_table(def: &EffectDefinition) -> Option<Table> {
    Table::try_from(def)
        .inspect_err(|e| tracing::error!(id = def.id, error = %e, "Failed to serialize effect"))
        .ok()
}

fn diff(def: &EffectDefinition, bundled: &EffectDefinition) -> Option<Table> {
    let changes = patch::diff(&to_table(def)?, &to_table(bundled)?, "id");
    if changes.is_empty() {
        return None;
    }
    let mut out = Table::from_iter([("id".to_string(), Value::String(def.id.clone()))]);
    out.extend(changes);
    // Every bundled override carries `reset` (possibly empty) so it stays
    // recognizable as an override if the bundled effect disappears
    out.entry(RESET_KEY).or_insert_with(|| Value::Array(Vec::new()));
    Some(out)
}

/// (old, new)
const RENAMED: [(&str, &str); 4] = [
    ("display_target", "display_targets"),
    ("fixed_duration", "ignore_effect_removed"),
    ("default_charges", "default_stacks"),
    ("refresh_scope", "tracked_per"),
];

/// On top of a bundled effect that has the new name, the old one would be the same field twice
fn rename_keys(entry: &mut Table) {
    for (old, new) in RENAMED {
        if let Some(value) = entry.remove(old) {
            entry.entry(new).or_insert(value);
        }
        let reset = entry.get_mut(RESET_KEY).and_then(Value::as_array_mut);
        for key in reset.into_iter().flatten().filter(|key| key.as_str() == Some(old)) {
            *key = Value::String(new.to_string());
        }
    }
}

fn merge(entry: &Table, bundled: Option<&EffectDefinition>) -> Result<EffectDefinition, toml::de::Error> {
    let base = bundled.and_then(to_table).unwrap_or_default();
    let mut changes = entry.clone();
    rename_keys(&mut changes);
    old_alerts::upgrade(&mut changes, bundled.is_some_and(|b| b.is_alert))?;
    let mut effect: EffectDefinition = Value::Table(patch::merge(&changes, base)).try_into()?;
    effect.is_duration_from_player = bundled.is_some() && entry.contains_key("duration_secs");
    Ok(effect)
}

pub fn eq_ignoring_toggles(a: &EffectDefinition, b: &EffectDefinition) -> bool {
    let mut a = a.clone();
    a.enabled = b.enabled;
    a.audio.enabled = b.audio.enabled;
    to_table(&a) == to_table(b)
}

#[cfg(test)]
#[path = "screen_change_tests.rs"]
mod screen_change_tests;
#[cfg(test)]
#[path = "user_overrides_tests.rs"]
mod tests;
