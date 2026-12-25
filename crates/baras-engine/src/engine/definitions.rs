use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::definitions_hash::DefinitionsHash;
use crate::dsl::loader::{add_to_index, definition_files};
use crate::dsl::{AreaDefinitions, AreaIndex, DslError, Layers, Level, Problem, load_area_definitions};
use crate::effects::{DefinitionSet, UserEffects, parse_effect_definitions, user_overrides};
use crate::facts::AreaCatalog;

/// An area's bosses and rules by its id; asked once per entry
pub type AreaLoader = dyn Fn(i64) -> Option<AreaDefinitions> + Send + Sync;

#[derive(Debug, thiserror::Error)]
pub enum DefinitionsError {
    #[error("no definitions folder at {}", .0.display())]
    NoFolder(PathBuf),
    #[error("could not read {}: {source}", crate::shown(.path))]
    Unreadable {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Invalid(#[from] DslError),
}

fn existing_folder(path: PathBuf) -> Result<PathBuf, DefinitionsError> {
    match path.is_dir() {
        true => Ok(path),
        false => Err(DefinitionsError::NoFolder(path)),
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Encounters
// ═══════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TimerScope {
    /// Every timer, dynamic models, cues
    #[default]
    All,
    /// Only what phases, counters and shields read; no models, no cues
    ForPhases,
}

/// Where bosses, phases and boss timers come from. A file that cannot be read is left out: see [`Self::problems`]
#[derive(Clone)]
pub struct Encounters {
    pub(super) files: EncounterFiles,
    pub(super) scope: TimerScope,
    problems: Vec<Problem>,
    /// None with a loader
    hash: Option<DefinitionsHash>,
}

impl Encounters {
    /// The definitions that come with BARAS
    #[cfg(feature = "bundled")]
    pub fn bundled() -> Self {
        let mut hash = DefinitionsHash::default();
        for (name, text) in crate::dsl::bundled::encounter_files() {
            hash.add(name, text.as_bytes());
        }
        let files = EncounterFiles {
            index: crate::dsl::bundled::area_index(),
            ..Default::default()
        };
        Self::from_files(files, Some(hash))
    }

    pub fn from_folder(path: impl Into<PathBuf>) -> Result<Self, DefinitionsError> {
        Self::from_files(EncounterFiles::default(), Some(DefinitionsHash::default())).add_folder(path.into(), false)
    }

    /// One definition file's text. Without an `[area]` its bosses are looked for everywhere
    pub fn from_toml(text: &str) -> Result<Self, DefinitionsError> {
        let (area_id, definitions) = AreaDefinitions::parse(text)?;
        let mut hash = DefinitionsHash::default();
        hash.add("", text.as_bytes());
        let files = EncounterFiles {
            texts: HashMap::from([(area_id, definitions)]),
            ..Default::default()
        };
        Ok(Self::from_files(files, Some(hash)))
    }

    /// `load` is asked once per entry into an area, by its id
    pub fn from_loader(load: impl Fn(i64) -> Option<AreaDefinitions> + Send + Sync + 'static) -> Self {
        let files = EncounterFiles {
            loader: Some(Arc::new(load)),
            ..Default::default()
        };
        Self::from_files(files, None)
    }

    fn from_files(files: EncounterFiles, hash: Option<DefinitionsHash>) -> Self {
        Self {
            files,
            scope: TimerScope::default(),
            problems: Vec::new(),
            hash,
        }
    }

    /// Your own on top, matched by the `area_id` of their `[area]`. An entry whose id is already there changes the
    /// fields it names, any other is added
    pub fn and_folder(self, path: impl Into<PathBuf>) -> Result<Self, DefinitionsError> {
        self.add_folder(path.into(), true)
    }

    fn add_folder(mut self, path: PathBuf, edits: bool) -> Result<Self, DefinitionsError> {
        let path = existing_folder(path)?;
        let unreadable = |source| DefinitionsError::Unreadable {
            path: path.clone(),
            source,
        };
        let files = definition_files(&path).map_err(unreadable)?;
        if let Some(hash) = &mut self.hash {
            if edits {
                hash.add("user", b"");
            }
            hash.add_folder(&path).map_err(unreadable)?;
        }
        let mut problems = add_to_index(&mut self.files.index, files, edits);
        if edits {
            let areas = self.files.index.values();
            for area in areas.filter(|area| area.edits.iter().any(|file| file.starts_with(&path))) {
                problems.extend(Layers::read(area.all_files()).problems);
            }
            problems.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        }
        problems.iter().for_each(Problem::log);
        self.problems.extend(problems);
        Ok(self)
    }

    /// The files in the folders and the entries of your own that are not used, and why. [`crate::check`] finds more
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// SHA-256 over the definition files and boss models: the same rules have the same one. None with a `loader`,
    /// whose areas nobody knows before they are entered
    pub fn hash(&self) -> Option<String> {
        self.hash.as_ref().map(DefinitionsHash::hex)
    }

    /// Where each area's definitions are. Without those of a `loader` or a text
    pub fn areas(&self) -> &AreaIndex {
        &self.files.index
    }

    /// No area has definitions
    pub fn is_empty(&self) -> bool {
        self.files.texts.is_empty() && self.files.index.is_empty() && self.files.loader.is_none()
    }

    /// The bosses of every area with a definition file, for [`crate::facts::runs`]. Without those of a `loader` or a
    /// single text
    pub fn catalog(&self) -> AreaCatalog {
        AreaCatalog::of_index(&self.files.index)
    }

    pub fn with_scope(self, scope: TimerScope) -> Self {
        Self { scope, ..self }
    }

    /// Also the sounds and countdowns the definitions have turned off, as most of BARAS's are
    pub fn with_all_sounds(mut self) -> Self {
        self.files.all_sounds = true;
        self
    }
}

#[derive(Clone, Default)]
pub(super) struct EncounterFiles {
    texts: HashMap<i64, AreaDefinitions>,
    index: AreaIndex,
    loader: Option<Arc<AreaLoader>>,
    all_sounds: bool,
}

impl EncounterFiles {
    pub fn into_loader(self) -> Arc<AreaLoader> {
        match self.loader {
            Some(loader) if self.index.is_empty() && !self.all_sounds => loader,
            _ => Arc::new(move |area_id: i64| {
                let mut area = self.load(area_id)?;
                if self.all_sounds {
                    let timers = area.bosses.iter_mut().flat_map(|boss| &mut boss.def.timers);
                    timers.for_each(|timer| timer.audio.enabled = true);
                }
                Some(area)
            }),
        }
    }

    fn load(&self, area_id: i64) -> Option<AreaDefinitions> {
        if let Some(text) = self.texts.get(&area_id) {
            return Some(text.clone());
        }
        if !self.index.contains_key(&area_id) {
            let anywhere = self.texts.get(&0).cloned();
            let found = anywhere.or_else(|| self.loader.as_ref().and_then(|loader| loader(area_id)));
            if found.is_some() {
                return found;
            }
        }
        load_area_definitions(&self.index, area_id)
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Effects
// ═══════════════════════════════════════════════════════════════════════════════

/// Where effects come from. A file that cannot be read is left out: see [`Self::problems`]
#[derive(Clone, Default)]
pub struct Effects {
    definitions: DefinitionSet,
    problems: Vec<Problem>,
}

impl Effects {
    /// The definitions that come with BARAS
    #[cfg(feature = "bundled")]
    pub fn bundled() -> Self {
        let mut definitions = DefinitionSet::new();
        for (name, text) in crate::dsl::bundled::effect_files() {
            match parse_effect_definitions(text) {
                Ok(config) => {
                    definitions.add_definitions(config.effects, false);
                }
                Err(e) => tracing::warn!(name, error = %e, "Skipping a bundled effect file"),
            }
        }
        Self::from_definitions(definitions)
    }

    pub fn from_folder(path: impl Into<PathBuf>) -> Result<Self, DefinitionsError> {
        Self::default().and_folder(path)
    }

    /// One definition file's text
    pub fn from_toml(text: &str) -> Result<Self, DefinitionsError> {
        let mut definitions = DefinitionSet::new();
        definitions.add_definitions(parse_effect_definitions(text)?.effects, false);
        Ok(Self::from_definitions(definitions))
    }

    pub fn from_definitions(definitions: DefinitionSet) -> Self {
        Self {
            definitions,
            ..Self::default()
        }
    }

    /// Add defaults that can be used as the base for user overrides.
    #[cfg(feature = "internals")]
    pub fn and_fallback_definitions(mut self, definitions: Vec<crate::effects::EffectDefinition>) -> Self {
        self.definitions.add_definitions(definitions, false);
        self
    }

    /// Your own on top: a definition replaces the one with its id. In `effects.toml`, the file BARAS keeps the player's
    /// own in, an entry holds only what it changes. Writes nothing
    pub fn and_folder(mut self, path: impl Into<PathBuf>) -> Result<Self, DefinitionsError> {
        let folder = existing_folder(path.into())?;
        let mut added = DefinitionSet::new();
        self.problems.extend(added.add_from_dir(&folder));
        self.definitions.add_definitions(added.iter().cloned().collect(), true);
        Ok(self.and_user_file(&folder.join(user_overrides::FILE_NAME)))
    }

    /// An `effects.toml` on its own. No file is no problem
    pub fn and_user_file(mut self, path: &Path) -> Self {
        let problems: Vec<Problem> = match UserEffects::read(path, &self.definitions) {
            Ok(user) => {
                let (effects, skipped) = user.resolve_with_skipped(&self.definitions);
                self.definitions.add_definitions(effects, true);
                skipped
                    .into_iter()
                    .map(|(item, reason)| Problem {
                        item,
                        ..Problem::of_file(path, Level::Error, "invalid", format!("skipped, {reason}"))
                    })
                    .collect()
            }
            Err(e) => vec![Problem::of_file(path, Level::Error, "unreadable", e.to_string())],
        };
        problems.iter().for_each(Problem::log);
        self.problems.extend(problems);
        self
    }

    /// The files in the folders, and the entries of an `effects.toml`, that are not used and why
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    pub(super) fn into_definitions(self) -> DefinitionSet {
        self.definitions
    }
}

#[cfg(test)]
#[path = "definitions_tests.rs"]
mod tests;
