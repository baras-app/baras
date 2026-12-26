use std::path::{Path, PathBuf};

use baras_engine::dsl::{LoadedBoss, build_area_index, load_area_definitions};
use baras_engine::talents::{TalentPicks, picked_talents, read_trees};
use baras_engine::{DefinitionsError, Effects, Encounters, Talents};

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
            // The app keeps backups and files of older versions beside them
            for path in used_of_app(user_folder).unwrap_or_else(|| vec![user_folder.clone()]) {
                check::refuse_errors(&path, Some(&folder))?;
            }
        }
        Ok(Self { folder, user_folder })
    }

    pub fn encounters(&self) -> Result<Encounters, CliError> {
        let folder = self.folder.join("encounters");
        let encounters = Encounters::from_folder(&folder)?;
        if encounters.is_empty() {
            return Err(CliError::EmptyDefinitions(folder));
        }
        match self.user_encounters() {
            Some(user) => Ok(encounters.and_folder(user)?),
            None => Ok(encounters),
        }
    }

    /// The folder of the app, or one with nothing but encounters
    fn user_encounters(&self) -> Option<PathBuf> {
        let folder = self.user_folder.as_ref()?;
        match used_of_app(folder) {
            Some(_) => self.user("encounters"),
            None => Some(folder.clone()),
        }
    }

    pub fn effects(&self) -> Result<Effects, DefinitionsError> {
        let effects = Effects::from_folder(self.folder.join("effects"))?;
        let effects = match self.user("effects") {
            Some(user) => effects.and_folder(user)?,
            None => effects,
        };
        // Where BARAS keeps the player's own
        match &self.user_folder {
            Some(folder) if folder.join("effects.toml").is_file() => effects.and_folder(folder),
            _ => Ok(effects),
        }
    }

    /// What the player picked in `talents.toml`, else the build we ship
    pub fn talents(&self) -> Result<Talents, CliError> {
        let picks = match &self.user_folder {
            Some(folder) => TalentPicks::load(&folder.join("talents.toml"))?,
            None => TalentPicks::default(),
        };
        Ok(picked_talents(&read_trees(&self.folder.join("talents")), &picks))
    }

    /// The bosses of one area, the player's own on top. None for an area without definitions
    pub fn bosses(&self, area_id: i64) -> Result<Option<Vec<LoadedBoss>>, CliError> {
        let folder = self.folder.join("encounters");
        let user = self.user_encounters();
        let index = build_area_index(&folder, user.as_deref()).map_err(CliError::read(&folder))?;
        Ok(load_area_definitions(&index, area_id).map(|area| area.bosses))
    }

    /// One's own can be of one kind only
    fn user(&self, kind: &str) -> Option<PathBuf> {
        let folder = self.user_folder.as_ref()?.join(kind);
        folder.is_dir().then_some(folder)
    }
}

/// What is read of the app's `definitions` folder. None for a folder of encounter files
fn used_of_app(folder: &Path) -> Option<Vec<PathBuf>> {
    let used = ["encounters", "effects", "effects.toml"].map(|name| folder.join(name));
    let used: Vec<_> = used.into_iter().filter(|path| path.exists()).collect();
    (!used.is_empty() || folder.join("talents.toml").is_file()).then_some(used)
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
