use std::io;
use std::path::{Path, PathBuf};

use baras_core::engine::DefinitionsError;
use baras_core::{Effects, Encounters};
use sha2::{Digest, Sha256};

use crate::LogArgs;
use crate::check;
use crate::error::CliError;

pub struct Definitions {
    pub folder: PathBuf,
    pub user_folder: Option<PathBuf>,
    /// Over the paths and contents of every definition file
    pub hash: String,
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
        let mut hasher = Sha256::new();
        hash_folder(&folder, &mut hasher)?;
        if let Some(user_folder) = &user_folder {
            check::refuse_errors(user_folder, Some(&folder))?;
            hasher.update(b"user");
            hash_folder(user_folder, &mut hasher)?;
        }
        let hash = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(Self {
            folder,
            user_folder,
            hash,
        })
    }

    pub fn encounters(&self) -> Result<Encounters, DefinitionsError> {
        let encounters = Encounters::folder(self.folder.join("encounters"))?;
        match self.user("encounters") {
            Some(user) => encounters.and_folder(user),
            None => Ok(encounters),
        }
    }

    pub fn effects(&self) -> Result<Effects, DefinitionsError> {
        let effects = Effects::folder(self.folder.join("effects"))?;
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

fn hash_folder(folder: &Path, hasher: &mut Sha256) -> Result<(), CliError> {
    let mut files = Vec::new();
    collect(folder, String::new(), &mut files).map_err(CliError::read(folder))?;
    files.sort();
    for (name, path) in files {
        let contents = std::fs::read(&path).map_err(CliError::read(&path))?;
        hasher.update((name.len() as u64).to_le_bytes());
        hasher.update(name.as_bytes());
        hasher.update((contents.len() as u64).to_le_bytes());
        hasher.update(&contents);
    }
    Ok(())
}

/// Names use `/` everywhere, so every system gets the same hash
fn collect(folder: &Path, prefix: String, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let Some(name) = path.file_name() else { continue };
        let name = format!("{prefix}{}", name.to_string_lossy());
        if path.is_dir() {
            collect(&path, name + "/", files)?;
        } else if name.ends_with(".toml") || name.ends_with(".model.json") {
            files.push((name, path));
        }
    }
    Ok(())
}
