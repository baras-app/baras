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

use baras_types::catalogue::TalentKind;
use serde::Deserialize;

use super::EffectDefinition;
use crate::dsl::loader::toml_files;
use crate::game_data::Discipline;

pub use detect::scan_logs;
pub use moves::{Move, MoveRecord, apply_move, plan_moves, set_enabled, undo_move};
pub use overlap::same_effect;
pub use patch::{apply_talents, patched_duration, patched_stacks, taken_patches};
pub use resolve::{ResolvedTalent, resolve_tree};
pub use state::{CatalogueState, Evidence, disc_key};

pub const CATALOGUE_VERSION: u32 = 1;

/// Catalogue-only facts about an effect; the tracker never reads them
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct CatalogueMeta {
    pub category: String,
    /// game_data | curated | log
    pub source: String,
    /// Local choice ID for each discipline where a talent grants the ability
    pub requires_talent: BTreeMap<String, String>,
    pub max_stacks: Option<i64>,
    /// The game's tooltip for the ability (or item), value tokens as `#`
    pub description: Option<String>,
    /// Tactical, implant or relic that grants the effect
    pub item: Option<String>,
    /// What logs showed, per discipline (`update.py --evidence`)
    pub log: BTreeMap<String, LogFacts>,
}

/// One discipline's log sightings of an effect, talents included
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct LogFacts {
    pub duration_secs: Option<f32>,
    pub max_stacks: Option<i64>,
    pub seen: u32,
    /// ok | exceeds (data too low) | unconfirmed (always ended early)
    pub verdict: String,
}

/// Log evidence that proves a pick: the local player cast `ability` or applied `effect`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DetectRule {
    pub ability: Option<i64>,
    pub effect: Option<i64>,
    /// Only counts once the effect reaches this many stacks
    pub charges_at_least: Option<i32>,
}

/// What a taken talent adds to a catalogue effect
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TalentPatch {
    pub effect: String,
    pub add: Added,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Added {
    pub duration_secs: f32,
    /// For display only: the tracker reads both from the log
    pub catalogue: AddedCounts,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AddedCounts {
    pub max_stacks: i64,
    pub charges: i64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Talent {
    pub id: String,
    pub name: String,
    pub ability_id: Option<i64>,
    pub icon: Option<String>,
    /// The game's tooltip, value tokens as `#`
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

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TalentTree {
    pub discipline: Discipline,
    pub mirror: Option<Discipline>,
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
struct FactsFile {
    version: u32,
    effect: Vec<facts::EffectFacts>,
}

#[derive(Deserialize)]
struct TalentsFile {
    version: u32,
    tree: Vec<TalentTree>,
}

#[derive(Debug, Clone, Default)]
pub struct Catalogue {
    pub effects: Vec<EffectDefinition>,
    pub meta: HashMap<String, CatalogueMeta>,
    pub trees: Vec<TalentTree>,
}

impl Catalogue {
    /// As `load_snapshot`; empty without a folder, or with a warning when it cannot be read
    pub fn load_dir(dir: &Path) -> Self {
        if !dir.is_dir() {
            return Self::default();
        }
        Self::load_snapshot(dir)
            .inspect_err(|error| tracing::warn!(%error, "Cannot load catalogue"))
            .unwrap_or_default()
    }

    /// The whole catalogue, or why it cannot be used
    pub fn load_snapshot(dir: &Path) -> Result<Self, String> {
        let mut cat = Self::default();
        for sub in ["effects", "talents"] {
            let mut paths = Vec::new();
            toml_files(&dir.join(sub), &mut paths).map_err(|e| e.to_string())?;
            for path in paths {
                std::fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|text| cat.add_file(sub, &text))
                    .map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
        cat.validate()?;
        Ok(cat)
    }

    /// `folder` says what the file holds: effects or talents
    fn add_file(&mut self, folder: &str, text: &str) -> Result<(), String> {
        if folder == "talents" {
            let file: TalentsFile = toml::from_str(text).map_err(|e| e.to_string())?;
            check_version(file.version)?;
            self.trees.extend(file.tree);
            return Ok(());
        }
        let file: FactsFile = toml::from_str(text).map_err(|e| e.to_string())?;
        check_version(file.version)?;
        for entry in file.effect {
            let (def, meta) = entry.into_definition()?;
            if self.contains(&def.id) {
                return Err(format!("duplicate catalogue effect id {}", def.id));
            }
            self.meta.insert(def.id.clone(), meta);
            self.effects.push(def);
        }
        Ok(())
    }

    /// Refuse an incomplete or inconsistent catalogue
    pub fn validate(&self) -> Result<(), String> {
        let disciplines: HashSet<_> = self.trees.iter().map(|t| t.discipline).collect();
        if self.effects.is_empty()
            || disciplines.len() != Discipline::all().len()
            || disciplines.len() != self.trees.len()
        {
            return Err("Incomplete catalogue".into());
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
                if !self.contains(&patch.effect) || !patch.add.duration_secs.is_finite() {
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
