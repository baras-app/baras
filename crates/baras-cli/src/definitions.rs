use std::path::{Path, PathBuf};

use baras_engine::dsl::{LoadedBoss, build_area_index, load_area_definitions};
use baras_engine::effects::catalogue::Catalogue;
use baras_engine::{DefinitionsError, Effects, Encounters};

use crate::LogArgs;
use crate::check;
use crate::error::CliError;

pub struct Definitions {
    folder: PathBuf,
    user_folder: Option<PathBuf>,
}

impl Definitions {
    /// Refuses definitions with errors: the numbers would be wrong without saying so
    pub fn load(args: &LogArgs) -> Result<Self, CliError> {
        let folder = match &args.definitions {
            Some(folder) => existing(folder)?,
            None => existing(&beside_program().unwrap_or_else(|| PathBuf::from("definitions")))?,
        };
        let user_folder = args.user_definitions.as_deref().map(existing).transpose()?;

        check::refuse_errors(&folder, None)?;
        if let Some(user_folder) = &user_folder {
            check::refuse_errors(user_folder, Some(&folder))?;
        }
        Ok(Self { folder, user_folder })
    }

    pub fn encounters(&self) -> Result<Encounters, CliError> {
        let folder = self.folder.join("encounters");
        let encounters = Encounters::from_folder(&folder)?;
        if encounters.is_empty() {
            return Err(CliError::EmptyDefinitions(folder));
        }
        let Some(user) = &self.user_folder else {
            return Ok(encounters);
        };
        // The folder of the app, or one with nothing but encounters
        let user = self.user("encounters").unwrap_or_else(|| user.clone());
        Ok(encounters.and_folder(user)?)
    }

    pub fn effects(&self) -> Result<Effects, DefinitionsError> {
        let effects = Effects::from_folder(self.folder.join("effects"))?;
        let effects = match self.user("effects") {
            Some(user) => effects.and_folder(user)?,
            None => effects,
        };
        // Where BARAS keeps the player's own
        match &self.user_folder {
            Some(folder) if folder.join("effects.toml").is_file() => {
                // Entries in it can be about the catalogue
                let catalogue = Catalogue::load_dir(&self.folder.join("catalogue"));
                effects.and_fallback_definitions(catalogue.effects).and_folder(folder)
            }
            _ => Ok(effects),
        }
    }

    /// The bosses of one area, the player's own on top. None for an area without definitions
    pub fn bosses(&self, area_id: i64) -> Result<Option<Vec<LoadedBoss>>, CliError> {
        let folder = self.folder.join("encounters");
        let user = self.user("encounters").or_else(|| self.user_folder.clone());
        let index = build_area_index(&folder, user.as_deref()).map_err(CliError::read(&folder))?;
        Ok(load_area_definitions(&index, area_id).map(|area| area.bosses))
    }

    /// One's own can be of one kind only
    fn user(&self, kind: &str) -> Option<PathBuf> {
        let folder = self.user_folder.as_ref()?.join(kind);
        folder.is_dir().then_some(folder)
    }
}

pub fn beside_program() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join("definitions"))
}

pub fn existing(folder: &Path) -> Result<PathBuf, CliError> {
    match folder.is_dir() {
        true => Ok(folder.to_path_buf()),
        false => Err(CliError::NoDefinitions(folder.to_path_buf())),
    }
}
