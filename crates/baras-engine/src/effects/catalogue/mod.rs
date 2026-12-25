//! Effect catalogue: the generated effect menu and talent trees (`definitions/catalogue/`).
//!
//! Catalogue effects join the bundled set as ordinary disabled definitions, so user
//! overrides and the tracker treat them like any other. Talent picks only patch the set
//! handed to the tracker (`apply_talents`); the rules for that live in the TOML.

mod detect;
mod facts;
mod moves;
mod overlap;
mod patch;
mod resolve;
mod state;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use toml::Table;
#[cfg(test)]
use toml::Value;

use super::EffectDefinition;
use crate::game_data::Discipline;

pub use detect::{LogScan, scan_logs};
pub use moves::{Move, MoveRecord, adopt, apply_move, plan_moves, undo_move};
pub use overlap::{same_effect, trigger_ids};
pub use patch::{apply_talents, patch_definition, patched_meta};
pub use resolve::{PickOrigin, ResolvedTalent, resolve_tree};
pub use state::{CatalogueState, RowEvidence, disc_key};

pub const CATALOGUE_VERSION: u32 = 1;

/// Catalogue-only facts stored next to an effect (`catalogue = { .. }`); the tracker never reads them
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CatalogueMeta {
    #[serde(default)]
    pub category: String,
    /// game_data | curated | log
    #[serde(default)]
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ability: Option<String>,
    /// Local choice ID for each discipline where a talent grants the ability
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub requires_talent: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_stacks: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charges: Option<i64>,
    /// The game's tooltip for the ability (or item), value tokens as `#`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Tactical, implant or relic that grants the effect
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// What logs showed, per discipline (`generate.py --evidence`)
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub log: BTreeMap<String, LogFacts>,
}

/// One discipline's log sightings of an effect, talents included
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LogFacts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_stacks: Option<i64>,
    #[serde(default)]
    pub seen: u32,
    /// ok | exceeds (data too low) | unconfirmed (always ended early)
    #[serde(default)]
    pub verdict: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TalentKind {
    /// One of three picks in a row
    Choice,
    /// Granted active ability
    Ability,
    /// Granted passive (fourth column)
    Passive,
    /// Always-on support talent, not drawn in the grid
    Core,
}

/// Log evidence that proves a pick: the local player cast `ability` or applied `effect`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetectRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ability: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<i64>,
    /// Only counts once the effect reaches this many stacks
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charges_at_least: Option<i32>,
    /// Why the rule exists (cast, own_effect, name, hand); informational
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

/// What a taken talent changes in a catalogue effect: `set` replaces keys, `add` adds to numbers.
/// A `catalogue` sub-table changes the catalogue facts instead of the definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentPatch {
    pub effect: String,
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub set: Table,
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub add: Table,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Talent {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub fqn: String,
    #[serde(default)]
    pub ability_id: Option<i64>,
    #[serde(default)]
    pub icon: Option<String>,
    /// The game's tooltip, value tokens as `#`
    #[serde(default)]
    pub description: Option<String>,
    pub level: u8,
    /// 1-3 picks or granted abilities, 4 discipline passives, 0 not drawn
    #[serde(default)]
    pub column: u8,
    pub kind: TalentKind,
    /// The game's default pick for the row
    #[serde(default)]
    pub default: bool,
    #[serde(default)]
    pub detect: Vec<DetectRule>,
    #[serde(default)]
    pub modifies: Vec<TalentPatch>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentTree {
    pub discipline: Discipline,
    #[serde(default)]
    pub class: String,
    #[serde(default)]
    pub mirror: Option<Discipline>,
    #[serde(default)]
    pub role: String,
    #[serde(default, rename = "talent")]
    pub talents: Vec<Talent>,
}

impl TalentTree {
    /// Choice rows, highest level first
    pub fn choice_levels(&self) -> Vec<u8> {
        let mut levels: Vec<u8> = self
            .talents
            .iter()
            .filter(|t| t.kind == TalentKind::Choice)
            .map(|t| t.level)
            .collect();
        levels.sort_unstable_by(|a, b| b.cmp(a));
        levels.dedup();
        levels
    }

    pub fn row(&self, level: u8) -> impl Iterator<Item = &Talent> {
        self.talents
            .iter()
            .filter(move |t| t.kind == TalentKind::Choice && t.level == level)
    }

    pub fn talent(&self, id: &str) -> Option<&Talent> {
        self.talents.iter().find(|t| t.id == id)
    }
}

#[derive(Deserialize)]
#[cfg(test)]
struct EffectsFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    effect: Vec<Table>,
}

#[derive(Deserialize)]
struct FactsFile {
    version: u32,
    effect: Vec<facts::EffectFacts>,
}

#[derive(Deserialize)]
struct TalentsFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    tree: Vec<TalentTree>,
}

#[derive(Debug, Clone, Default)]
pub struct Catalogue {
    pub effects: Vec<EffectDefinition>,
    pub meta: HashMap<String, CatalogueMeta>,
    pub trees: Vec<TalentTree>,
}

impl Catalogue {
    /// Load a snapshot for local diagnostics, logging an error if it is unavailable.
    pub fn load_dir(dir: &Path) -> Self {
        Self::load_snapshot(dir)
            .inspect_err(|error| tracing::warn!(%error, "Cannot load catalogue"))
            .unwrap_or_default()
    }

    /// Load a complete bundled TOML snapshot.
    pub fn load_snapshot(dir: &Path) -> Result<Self, String> {
        let mut cat = Self::default();
        for sub in ["effects", "talents"] {
            let mut paths = Vec::new();
            for entry in std::fs::read_dir(dir.join(sub)).map_err(|e| e.to_string())? {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.extension().is_some_and(|x| x == "toml") {
                    paths.push(path);
                }
            }
            paths.sort();
            for path in paths {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                let document = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
                cat.add_document(&format!("{sub}/{name}"), document)?;
            }
        }
        cat.validate()?;
        Ok(cat)
    }

    /// Add a TOML document from the bundled snapshot or the converted upstream cache.
    pub fn add_document(&mut self, path: &str, document: Table) -> Result<(), String> {
        let parse_error = |e: toml::de::Error| format!("{path}: {e}");
        if path.starts_with("effects/") {
            let file: FactsFile = document.try_into().map_err(parse_error)?;
            check_version(file.version)?;
            for entry in file.effect {
                let (def, meta) = entry.into_definition()?;
                self.insert_effect(def, meta)?;
            }
        } else if path.starts_with("talents/") {
            let file: TalentsFile = document.try_into().map_err(parse_error)?;
            check_version(file.version)?;
            self.trees.extend(file.tree);
        } else {
            return Err(format!("Unexpected catalogue file {path}"));
        }
        Ok(())
    }

    fn insert_effect(&mut self, def: EffectDefinition, meta: CatalogueMeta) -> Result<(), String> {
        if self.meta.contains_key(&def.id) {
            return Err(format!("duplicate catalogue effect id {}", def.id));
        }
        self.meta.insert(def.id.clone(), meta);
        self.effects.push(def);
        Ok(())
    }

    /// Reject incomplete or internally inconsistent snapshots before activating them.
    pub fn validate(&self) -> Result<(), String> {
        let disciplines: HashSet<_> = self.trees.iter().map(|t| t.discipline).collect();
        if self.effects.is_empty()
            || disciplines.len() != Discipline::all().len()
            || disciplines.len() != self.trees.len()
        {
            return Err("Incomplete catalogue snapshot".into());
        }
        for tree in &self.trees {
            let talents: HashSet<_> = tree.talents.iter().map(|t| &t.id).collect();
            if talents.len() != tree.talents.len() || tree.choice_levels().is_empty() {
                return Err(format!("Invalid talent tree for {:?}", tree.discipline));
            }
            for level in tree.choice_levels() {
                let row: Vec<_> = tree.row(level).collect();
                if row.len() != 3 || row.iter().filter(|t| t.default).count() > 1 {
                    return Err(format!("Invalid talent row {level} for {:?}", tree.discipline));
                }
            }
            for patch in tree.talents.iter().flat_map(|t| &t.modifies) {
                if !self.contains(&patch.effect)
                    || [&patch.set, &patch.add].into_iter().any(|keys| {
                        keys.iter().any(|(key, value)| match key.as_str() {
                            "duration_secs" => !value.is_integer() && !value.is_float(),
                            "catalogue" => value.as_table().is_none_or(|t| {
                                t.iter()
                                    .any(|(k, v)| !matches!(k.as_str(), "max_stacks" | "charges") || !v.is_integer())
                            }),
                            _ => true,
                        })
                    })
                {
                    return Err(format!("Invalid talent patch for {}", patch.effect));
                }
            }
        }
        for def in &self.effects {
            let requirements = &self.meta[&def.id].requires_talent;
            if !requirements.is_empty()
                && (requirements.len() != def.disciplines.len()
                    || def.disciplines.iter().any(|&d| {
                        requirements
                            .get(&disc_key(d))
                            .and_then(|id| self.tree(d)?.talent(id))
                            .is_none_or(|t| t.kind != TalentKind::Choice)
                    }))
            {
                return Err(format!("Invalid talent requirement for {}", def.id));
            }
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn add_effects_toml(&mut self, text: &str) -> Result<(), String> {
        let file: EffectsFile = toml::from_str(text).map_err(|e| e.to_string())?;
        check_version(file.version)?;
        for mut table in file.effect {
            let meta = match table.remove("catalogue") {
                Some(v) => v.try_into::<CatalogueMeta>().map_err(|e| e.to_string())?,
                None => CatalogueMeta::default(),
            };
            let def: EffectDefinition = Value::Table(table).try_into().map_err(|e| e.to_string())?;
            self.insert_effect(def, meta)?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn add_talents_toml(&mut self, text: &str) -> Result<(), String> {
        let file: TalentsFile = toml::from_str(text).map_err(|e| e.to_string())?;
        check_version(file.version)?;
        self.trees.extend(file.tree);
        Ok(())
    }

    /// Take tooltips this snapshot lacks from another one (downloads leave them out)
    pub fn fill_descriptions(&mut self, from: &Self) {
        for (id, meta) in &mut self.meta {
            if meta.description.is_none() {
                meta.description = from.meta.get(id).and_then(|m| m.description.clone());
            }
        }
        for tree in &mut self.trees {
            let Some(other) = from.tree(tree.discipline) else {
                continue;
            };
            for talent in tree.talents.iter_mut().filter(|t| t.description.is_none()) {
                talent.description = other.talent(&talent.id).and_then(|t| t.description.clone());
            }
        }
    }

    pub fn tree(&self, discipline: Discipline) -> Option<&TalentTree> {
        self.trees.iter().find(|t| t.discipline == discipline)
    }

    pub fn contains(&self, id: &str) -> bool {
        self.meta.contains_key(id)
    }

    /// Catalogue effects scoped to `discipline`
    pub fn effects_for(&self, discipline: Discipline) -> impl Iterator<Item = &EffectDefinition> {
        self.effects.iter().filter(move |e| e.disciplines.contains(&discipline))
    }
}

fn check_version(version: u32) -> Result<(), String> {
    match version {
        CATALOGUE_VERSION => Ok(()),
        v => Err(format!("catalogue version {v}, expected {CATALOGUE_VERSION}")),
    }
}
