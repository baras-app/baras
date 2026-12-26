use std::collections::{HashMap, HashSet};
use std::path::Path;

use baras_types::{AbilitySelector, Condition, EffectSelector};

use super::user_overrides::FILE_NAME as USER_FILE;
use super::{DefId, EffectDefinition, LoadedEffect, parse_effect_definitions};
use crate::dsl::Trigger;
use crate::dsl::{Level, Problem};

#[derive(Debug, Clone, Default)]
struct Index {
    by_id: HashMap<u64, Vec<DefId>>,
    by_name: HashMap<String, Vec<DefId>>,
}

impl Index {
    fn add_effect(&mut self, selector: &EffectSelector, def: DefId) {
        match selector {
            EffectSelector::Id(id) => self.by_id.entry(*id).or_default().push(def),
            EffectSelector::Name(name) => self.by_name.entry(name.to_lowercase()).or_default().push(def),
        }
    }

    fn add_ability(&mut self, selector: &AbilitySelector, def: DefId) {
        match selector {
            AbilitySelector::Id(id) => self.by_id.entry(*id).or_default().push(def),
            AbilitySelector::Name(name) => self.by_name.entry(name.to_lowercase()).or_default().push(def),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DefinitionSet {
    defs: Vec<LoadedEffect>,
    /// Definition ID string -> index into `defs`
    ids: HashMap<String, DefId>,
    /// Triggers on game effects
    effects: Index,
    /// Triggers on casts and hits
    abilities: Index,
    /// `refresh_abilities` entries
    refresh: Index,
    aoe_refresh_ability_ids: HashSet<u64>,
    aoe_refresh_ability_names: HashSet<String>,
    /// A modifier has a trigger, or a trigger needs the stack counts kept with them
    reads_signals: bool,
    /// Game effects that conditions ask about, disabled definitions included: one switched on in a fight knows them
    asked_ids: HashSet<u64>,
    asked_names: Vec<String>,
    asked_ability_ids: HashSet<u64>,
    asked_ability_names: Vec<String>,
    asks_health: bool,
    /// Those whose trigger is a state, asked after each line
    by_state: Vec<DefId>,
    is_partial: bool,
}

impl DefinitionSet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns duplicate IDs (skipped, or replaced with `overwrite`).
    pub fn add_definitions(&mut self, definitions: Vec<EffectDefinition>, overwrite: bool) -> Vec<String> {
        let mut duplicates = Vec::new();
        for def in definitions {
            if let Some(&id) = self.ids.get(&def.id) {
                duplicates.push(def.id.clone());
                if overwrite {
                    self.defs[id.0 as usize] = LoadedEffect::new(def);
                }
                continue;
            }
            self.ids.insert(def.id.clone(), DefId(self.defs.len() as u32));
            self.defs.push(LoadedEffect::new(def));
        }
        self.rebuild_indexes();
        duplicates
    }

    /// Leaves out the `custom.toml` template, and the player's own file, whose entries need `UserEffects`. The first
    /// definition of an id wins. Returns the files that could not be read, which are logged too.
    pub fn add_from_dir(&mut self, dir: &Path) -> Vec<Problem> {
        let unreadable = |path: &Path, e: &dyn std::fmt::Display| {
            let problem = Problem::of_file(path, Level::Error, "unreadable", e.to_string());
            problem.log();
            problem
        };
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) => {
                self.is_partial = true;
                return vec![unreadable(dir, &e)];
            }
        };
        // Sorted so first-wins duplicate resolution is deterministic
        let mut files: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|ext| ext == "toml")
                    && p.file_name().is_none_or(|n| n != "custom.toml" && n != USER_FILE)
            })
            .collect();
        files.sort();

        let mut problems = Vec::new();
        for path in files {
            let contents = match std::fs::read_to_string(&path) {
                Ok(contents) => contents,
                Err(e) => {
                    problems.push(unreadable(&path, &e));
                    continue;
                }
            };
            match parse_effect_definitions(&contents) {
                Ok(config) => {
                    let count = config.effects.len();
                    self.add_definitions(config.effects, false);
                    tracing::debug!(file = ?path.file_name().unwrap_or_default(), count, "Loaded effect definitions");
                }
                Err(e) => problems.push(unreadable(&path, &e)),
            }
        }
        self.is_partial |= !problems.is_empty();
        problems
    }

    /// A file of `add_from_dir` could not be read, so an id that is missing says nothing
    pub(super) fn is_partial(&self) -> bool {
        self.is_partial
    }

    fn rebuild_indexes(&mut self) {
        let (mut effects, mut abilities, mut refresh) = (Index::default(), Index::default(), Index::default());
        self.aoe_refresh_ability_ids.clear();
        self.aoe_refresh_ability_names.clear();
        self.asked_ids.clear();
        self.asked_names.clear();
        self.asked_ability_ids.clear();
        self.asked_ability_names.clear();
        self.asks_health = false;
        self.by_state.clear();

        for (i, def) in self.defs.iter().enumerate() {
            let id = DefId(i as u32);
            for trigger in def.trigger.branches() {
                trigger.effects().iter().for_each(|s| effects.add_effect(s, id));
                trigger.abilities().iter().for_each(|s| abilities.add_ability(s, id));
            }
            for r in &def.refresh_abilities {
                refresh.add_ability(r.ability(), id);
                if def.is_aoe_refresh && def.enabled {
                    match r.ability() {
                        AbilitySelector::Id(ability_id) => self.aoe_refresh_ability_ids.insert(*ability_id),
                        AbilitySelector::Name(name) => self.aoe_refresh_ability_names.insert(name.to_lowercase()),
                    };
                }
            }
            let conditions = (def.conditions.iter())
                .chain(def.modifiers.iter().flat_map(|modifier| &modifier.conditions))
                .chain(def.alerts.iter().flat_map(|alert| &alert.conditions));
            if def
                .trigger
                .any_branch(&|t| matches!(t, Trigger::HealthBelow { .. } | Trigger::While))
            {
                self.by_state.push(id);
            }
            self.asks_health |= conditions.clone().any(Condition::reads_health);
            let triggers = def.modifiers.iter().filter_map(|modifier| modifier.trigger.as_ref());
            let canceled = triggers.clone().flat_map(Trigger::canceled_casts);
            for selector in conditions
                .clone()
                .flat_map(Condition::ability_selectors)
                .chain(canceled)
            {
                match selector {
                    AbilitySelector::Id(ability_id) => {
                        self.asked_ability_ids.insert(*ability_id);
                    }
                    AbilitySelector::Name(name) => self.asked_ability_names.push(name.clone()),
                }
            }
            let died_with = triggers.flat_map(Trigger::died_with);
            for selector in conditions.flat_map(Condition::effect_selectors).chain(died_with) {
                match selector {
                    EffectSelector::Id(effect_id) => {
                        self.asked_ids.insert(*effect_id);
                    }
                    EffectSelector::Name(name) => self.asked_names.push(name.clone()),
                }
            }
        }
        self.asks_health |= !self.by_state.is_empty();
        (self.effects, self.abilities, self.refresh) = (effects, abilities, refresh);
        let counts_stacks = |t: &Trigger| matches!(t, Trigger::ChargesChanged { .. });
        let reads_signals = self
            .enabled()
            .any(|d| d.modifiers.iter().any(|m| m.trigger.is_some()) || d.trigger.any_branch(&counts_stacks));
        self.reads_signals = reads_signals;
    }

    fn lookup(&self, index: &Index, id: u64, name: Option<&str>) -> Vec<(DefId, &LoadedEffect)> {
        let by_name = name
            .filter(|_| !index.by_name.is_empty())
            .and_then(|n| index.by_name.get(&n.to_lowercase()));
        let mut out: Vec<(DefId, &LoadedEffect)> = Vec::new();
        for &def_id in index.by_id.get(&id).into_iter().chain(by_name).flatten() {
            let def = self.def(def_id);
            if def.enabled && !out.iter().any(|(d, _)| *d == def_id) {
                out.push((def_id, def));
            }
        }
        out
    }

    pub(crate) fn def(&self, id: DefId) -> &LoadedEffect {
        &self.defs[id.0 as usize]
    }

    pub(crate) fn id_of(&self, id: &str) -> Option<DefId> {
        self.ids.get(id).copied()
    }

    pub fn get(&self, id: &str) -> Option<&EffectDefinition> {
        self.id_of(id).map(|d| &self.def(d).def)
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }

    pub(crate) fn find_matching(&self, effect_id: u64, effect_name: Option<&str>) -> Vec<(DefId, &LoadedEffect)> {
        self.lookup(&self.effects, effect_id, effect_name)
    }

    pub(crate) fn find_ability_cast_matching(
        &self,
        ability_id: u64,
        ability_name: Option<&str>,
    ) -> Vec<(DefId, &LoadedEffect)> {
        self.lookup(&self.abilities, ability_id, ability_name)
    }

    pub(crate) fn find_refreshable_by(
        &self,
        ability_id: u64,
        ability_name: Option<&str>,
    ) -> Vec<(DefId, &LoadedEffect)> {
        self.lookup(&self.refresh, ability_id, ability_name)
    }

    pub(crate) fn asks_about(&self, effect_id: u64, effect_name: &str) -> bool {
        self.asked_ids.contains(&effect_id) || self.asked_names.iter().any(|n| n.eq_ignore_ascii_case(effect_name))
    }

    pub(crate) fn asks_ability(&self, ability_id: u64, ability_name: &str) -> bool {
        self.asked_ability_ids.contains(&ability_id)
            || (self.asked_ability_names.iter()).any(|n| n.eq_ignore_ascii_case(ability_name))
    }

    pub(crate) fn started_by_state(&self) -> &[DefId] {
        &self.by_state
    }

    pub(crate) fn asks_health(&self) -> bool {
        self.asks_health
    }

    /// Else the per-batch modifier pass is skipped
    pub(crate) fn reads_signals(&self) -> bool {
        self.reads_signals
    }

    pub(crate) fn is_aoe_refresh(&self, ability_id: u64, ability_name: &str) -> bool {
        self.aoe_refresh_ability_ids.contains(&ability_id)
            || (!self.aoe_refresh_ability_names.is_empty()
                && self.aoe_refresh_ability_names.contains(&ability_name.to_lowercase()))
    }

    pub fn iter(&self) -> impl Iterator<Item = &EffectDefinition> {
        self.defs.iter().map(|loaded| &loaded.def)
    }

    pub fn enabled(&self) -> impl Iterator<Item = &EffectDefinition> {
        self.iter().filter(|def| def.enabled)
    }
}
