use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::LogArgs;
use crate::check;
use crate::error::CliError;

pub struct Definitions {
    #[allow(dead_code)] // read by parse_log
    pub folder: PathBuf,
    #[allow(dead_code)]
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

        check::report(&folder, None)?;
        let mut hasher = Sha256::new();
        hash_folder(&folder, &mut hasher)?;
        if let Some(user_folder) = &user_folder {
            check::report(user_folder, Some(&folder))?;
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
