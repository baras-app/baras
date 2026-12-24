use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use baras_types::TimerDisplay;

use crate::dsl::{AreaDefinitions, AreaIndex, DslError, build_area_index, load_area_definitions};
use crate::effects::{DefinitionSet, EffectTracker, parse_effect_definitions};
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

/// Where bosses, phases and boss timers come from. A file that cannot be read is logged and left out.
#[derive(Clone)]
pub struct Encounters {
    pub(super) files: EncounterFiles,
    pub(super) preferences: TimerPreferences,
    pub(super) display: TimerDisplay,
    pub(super) board: bool,
    pub(super) scope: TimerScope,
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
        }
    }

    /// Your own on top: `<name>_custom.toml` edits the bosses of `<name>.toml`, any other file replaces its area
    pub fn and_folder(self, path: impl Into<PathBuf>) -> Result<Self, DefinitionsError> {
        self.add_folder(path.into(), true)
    }

    fn add_folder(mut self, path: PathBuf, edits: bool) -> Result<Self, DefinitionsError> {
        let path = existing_folder(path)?;
        let index = build_area_index(&path).map_err(DefinitionsError::Unreadable)?;
        self.files.index.extend(index);
        if edits {
            self.files.user_dir = Some(path);
        }
        Ok(self)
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
        load_area_definitions(&self.index, area_id, self.user_dir.as_deref(), false)
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Effects
// ═══════════════════════════════════════════════════════════════════════════════

/// Where effects come from, and how long the player's own ones last
#[derive(Clone, Default)]
pub struct Effects {
    definitions: DefinitionSet,
    alacrity: f32,
    latency_ms: i16,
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

    /// Your own on top: a definition replaces the one with its id
    pub fn and_folder(mut self, path: impl Into<PathBuf>) -> Result<Self, DefinitionsError> {
        let mut added = DefinitionSet::new();
        added.add_from_dir(&existing_folder(path.into())?);
        self.definitions.add_definitions(added.iter().cloned().collect(), true);
        Ok(self)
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
