use std::ops::Deref;
use std::path::{Path, PathBuf};

use hashbrown::HashSet;

use super::BossEncounterDefinition;
use super::check::{Level, Problem, validate_boss};
use super::loader::definition_exists;
use crate::timers::reactive::model_path_for;

#[derive(Debug, Clone)]
pub struct LoadedBoss {
    pub def: BossEncounterDefinition,
    all_npc_ids: HashSet<i64>,
    /// Generated boss model beside the definition file, when one ships (set by the loader)
    pub model_path: Option<PathBuf>,
}

impl LoadedBoss {
    pub fn new(def: BossEncounterDefinition) -> Self {
        Self::from_file(def, Path::new(""))
    }

    fn from_file(def: BossEncounterDefinition, file: &Path) -> Self {
        validate_boss(&def, file)
            .iter()
            .filter(|p| p.level == Level::Error || p.code == "never-fires")
            .for_each(Problem::log);
        Self {
            all_npc_ids: def.all_entity_ids().collect(),
            def,
            model_path: None,
        }
    }

    pub(crate) fn with_model_path(mut self, model_path: Option<PathBuf>) -> Self {
        self.model_path = model_path;
        self
    }

    pub fn for_file(bosses: Vec<BossEncounterDefinition>, file_path: &Path) -> Vec<Self> {
        let model_path = Some(model_path_for(file_path)).filter(|p| definition_exists(p));
        bosses
            .into_iter()
            .map(|def| Self::from_file(def, file_path).with_model_path(model_path.clone()))
            .collect()
    }

    pub(crate) fn matches_npc_id(&self, npc_id: i64) -> bool {
        self.all_npc_ids.contains(&npc_id)
    }
}

impl Deref for LoadedBoss {
    type Target = BossEncounterDefinition;

    fn deref(&self) -> &BossEncounterDefinition {
        &self.def
    }
}

impl From<BossEncounterDefinition> for LoadedBoss {
    fn from(def: BossEncounterDefinition) -> Self {
        Self::new(def)
    }
}
