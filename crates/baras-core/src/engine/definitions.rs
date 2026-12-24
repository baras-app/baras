use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use baras_types::TimerDisplay;

use crate::dsl::check::{Level, Problem};
use crate::dsl::{AreaDefinitions, AreaIndex, DslError, index_areas, load_area_definitions, skipped_overlays};
use crate::effects::{DefinitionSet, EffectTracker, UserEffects, parse_effect_definitions, user_overrides};
use crate::timers::TimerPreferences;

/// An area's bosses and rules by its id; asked once per entry
pub type AreaLoader = dyn Fn(i64) -> Option<AreaDefinitions> + Send + Sync;

#[derive(Debug, thiserror::Error)]
pub enum DefinitionsError {
    #[error("no definitions folder at {}", .0.display())]
    NoFolder(PathBuf),
    #[error("{0}")]
    Unreadable(String),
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
    pub(super) preferences: TimerPreferences,
    pub(super) display: TimerDisplay,
    pub(super) board: bool,
    pub(super) scope: TimerScope,
    problems: Vec<Problem>,
}

impl Encounters {
    /// The definitions that come with BARAS
    #[cfg(feature = "bundled")]
    pub fn bundled() -> Self {
        Self::from_files(EncounterFiles {
            index: crate::dsl::bundled::area_index(),
            ..Default::default()
        })
    }

    pub fn folder(path: impl Into<PathBuf>) -> Result<Self, DefinitionsError> {
        Self::from_files(EncounterFiles::default()).add_folder(path.into(), false)
    }

    /// One definition file's text. Without an `[area]` its bosses are looked for everywhere
    pub fn toml(text: &str) -> Result<Self, DefinitionsError> {
        let (area_id, definitions) = AreaDefinitions::parse(text)?;
        Ok(Self::from_files(EncounterFiles {
            texts: HashMap::from([(area_id, definitions)]),
            ..Default::default()
        }))
    }

    pub fn loader(loader: Arc<AreaLoader>) -> Self {
        Self::from_files(EncounterFiles {
            loader: Some(loader),
            ..Default::default()
        })
    }

    fn from_files(files: EncounterFiles) -> Self {
        Self {
            files,
            preferences: TimerPreferences::new(),
            display: TimerDisplay::default(),
            board: false,
            scope: TimerScope::default(),
            problems: Vec::new(),
        }
    }

    /// Your own on top: `<name>_custom.toml` edits the bosses of `<name>.toml`, any other file replaces its area
    pub fn and_folder(self, path: impl Into<PathBuf>) -> Result<Self, DefinitionsError> {
        self.add_folder(path.into(), true)
    }

    fn add_folder(mut self, path: PathBuf, edits: bool) -> Result<Self, DefinitionsError> {
        let path = existing_folder(path)?;
        let (index, mut problems) = index_areas(&path).map_err(DefinitionsError::Unreadable)?;
        self.files.index.extend(index);
        problems.extend(skipped_overlays(&self.files.index, &path, edits));
        if edits
            && let Some(before) = self.files.user_dir.replace(path.clone())
            && before != path
        {
            problems.extend(skipped_overlays(&self.files.index, &before, false));
        }
        problems.iter().for_each(Problem::log);
        self.problems.extend(problems);
        Ok(self)
    }

    /// The files in the folders that are not used, or that replace another one, and why
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    pub fn with_preferences(self, preferences: TimerPreferences) -> Self {
        Self { preferences, ..self }
    }

    pub fn with_display(self, display: TimerDisplay) -> Self {
        Self { display, ..self }
    }

    /// Also run the models the Boss Priority board shows
    pub fn with_boss_board(self, board: bool) -> Self {
        Self { board, ..self }
    }

    pub fn scope(self, scope: TimerScope) -> Self {
        Self { scope, ..self }
    }
}

#[derive(Clone, Default)]
pub(super) struct EncounterFiles {
    texts: HashMap<i64, AreaDefinitions>,
    index: AreaIndex,
    user_dir: Option<PathBuf>,
    loader: Option<Arc<AreaLoader>>,
}

impl EncounterFiles {
    pub fn into_loader(self) -> Arc<AreaLoader> {
        match self.loader {
            Some(loader) if self.index.is_empty() => loader,
            _ => Arc::new(move |area_id: i64| self.load(area_id)),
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
        load_area_definitions(&self.index, area_id, self.user_dir.as_deref())
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Effects
// ═══════════════════════════════════════════════════════════════════════════════

/// Where effects come from, and how long the player's own ones last. A file that cannot be read is left out: see
/// [`Self::problems`]
#[derive(Clone, Default)]
pub struct Effects {
    definitions: DefinitionSet,
    alacrity: f32,
    latency_ms: i16,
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
        Self::definitions(definitions)
    }

    pub fn folder(path: impl Into<PathBuf>) -> Result<Self, DefinitionsError> {
        Self::default().and_folder(path)
    }

    /// One definition file's text
    pub fn toml(text: &str) -> Result<Self, DefinitionsError> {
        let mut definitions = DefinitionSet::new();
        definitions.add_definitions(parse_effect_definitions(text)?.effects, false);
        Ok(Self::definitions(definitions))
    }

    pub fn definitions(definitions: DefinitionSet) -> Self {
        Self {
            definitions,
            ..Self::default()
        }
    }

    /// Your own on top: a definition replaces the one with its id. In `effects.toml`, the file BARAS keeps the player's
    /// own in, an entry holds only what it changes. Writes nothing
    pub fn and_folder(mut self, path: impl Into<PathBuf>) -> Result<Self, DefinitionsError> {
        let folder = existing_folder(path.into())?;
        let mut added = DefinitionSet::new();
        self.problems.extend(added.add_from_dir(&folder));
        self.definitions.add_definitions(added.iter().cloned().collect(), true);
        self.add_user_file(&folder.join(user_overrides::FILE_NAME));
        Ok(self)
    }

    fn add_user_file(&mut self, path: &Path) {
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
    }

    /// The files in the folders, and the entries of an `effects.toml`, that are not used and why
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    pub fn alacrity(self, percent: f32) -> Self {
        Self {
            alacrity: percent,
            ..self
        }
    }

    /// Added to durations that alacrity shortens. May be negative
    pub fn latency_ms(self, latency_ms: i16) -> Self {
        Self { latency_ms, ..self }
    }

    pub(super) fn into_tracker(self) -> EffectTracker {
        let mut tracker = EffectTracker::new(self.definitions);
        tracker.set_alacrity(self.alacrity);
        tracker.set_latency(self.latency_ms);
        tracker
    }
}

#[cfg(test)]
#[path = "definitions_tests.rs"]
mod tests;
