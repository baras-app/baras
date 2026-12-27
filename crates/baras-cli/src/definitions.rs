use std::path::{Path, PathBuf};

use baras_engine::dsl::{LoadedBoss, build_area_index, load_area_definitions};
use baras_engine::shown;
use baras_engine::talents::{TalentPicks, TalentPicksError, picked_talents, read_trees};
use baras_engine::{Effects, Encounters, Talents};

use crate::LogArgs;
use crate::error::CliError;
use crate::{check, stderr};

pub struct Definitions {
    folder: PathBuf,
    user_folder: Option<PathBuf>,
}

impl Definitions {
    /// Refuses mistakes in the definitions that come with BARAS, and only warns of those in the player's own
    pub fn load(args: &LogArgs) -> Result<Self, CliError> {
        let folder = match &args.definitions {
            Some(folder) => existing(folder)?,
            None => existing(&beside_program().unwrap_or_else(|| PathBuf::from("definitions")))?,
        };
        let user_folder = args.user_definitions.clone();
        if let Some(missing) = user_folder.as_ref().filter(|folder| !folder.is_dir()) {
            return Err(CliError::NoUserDefinitions(missing.clone()));
        }

        check::refuse_errors(&folder)?;
        let definitions = Self { folder, user_folder };
        definitions.warn_of_mistakes()?;
        Ok(definitions)
    }

    fn warn_of_mistakes(&self) -> Result<(), CliError> {
        let Some(user_folder) = &self.user_folder else {
            return Ok(());
        };
        // The app keeps backups and files of older versions beside them
        let used = used_of_app(user_folder);
        if used.is_none() && !has_files(user_folder) {
            stderr::warning(format_args!(
                "no definitions in {}, the folder passed with --user-definitions",
                shown(user_folder)
            ));
        }
        let mut mistakes = Vec::new();
        for path in used.unwrap_or_else(|| vec![user_folder.clone()]) {
            mistakes.extend(check::errors_in(&path, Some(&self.folder))?);
        }
        if mistakes.is_empty() {
            return Ok(());
        }
        // On a line the check explains itself it leaves out the loader's word, which says what became of the entry
        for problem in self.encounters()?.problems() {
            if problem.item != "file" && !mistakes.contains(problem) {
                mistakes.push(problem.clone());
            }
        }
        mistakes.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        for mistake in mistakes {
            stderr::problem(&check::as_warning(mistake));
        }
        Ok(())
    }

    pub fn encounters(&self) -> Result<Encounters, CliError> {
        let folder = self.shipped("encounters")?;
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

    pub fn effects(&self) -> Result<Effects, CliError> {
        let effects = Effects::from_folder(self.shipped("effects")?)?;
        let effects = match self.user("effects") {
            Some(user) => effects.and_folder(user)?,
            None => effects,
        };
        // Where BARAS keeps the player's own
        match &self.user_folder {
            Some(folder) if folder.join("effects.toml").is_file() => Ok(effects.and_folder(folder)?),
            _ => Ok(effects),
        }
    }

    /// What the player picked in `talents.toml`, else the build we ship
    pub fn talents(&self) -> Result<Talents, CliError> {
        let picks = match &self.user_folder {
            Some(folder) => match TalentPicks::load(&folder.join("talents.toml")) {
                Err(e @ (TalentPicksError::Parse(..) | TalentPicksError::Newer(..))) => {
                    stderr::warning(format_args!("going on with the talents that come with BARAS: {e}"));
                    TalentPicks::default()
                }
                picks => picks?,
            },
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

    fn shipped(&self, kind: &str) -> Result<PathBuf, CliError> {
        let folder = self.folder.join(kind);
        match folder.is_dir() {
            true => Ok(folder),
            false => Err(CliError::EmptyDefinitions(folder)),
        }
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

/// Looks in the folders in it too, as the loader does
pub fn has_files(folder: &Path) -> bool {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).any(|path| match path.is_dir() {
        true => has_files(&path),
        false => path.extension().is_some_and(|ext| ext == "toml"),
    })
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
