use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// Over the names and contents of the files that make the rules
#[derive(Clone, Default)]
pub(super) struct DefinitionsHash(Sha256);

impl DefinitionsHash {
    pub fn add(&mut self, name: &str, contents: &[u8]) {
        for part in [name.as_bytes(), contents] {
            self.0.update((part.len() as u64).to_le_bytes());
            self.0.update(part);
        }
    }

    /// Every definition file and boss model below it. One that cannot be read counts as empty: it is not used either
    pub fn add_folder(&mut self, folder: &Path) -> io::Result<()> {
        let mut files = Vec::new();
        collect(folder, "", &mut files)?;
        files.sort();
        for (name, path) in files {
            self.add(&name, &std::fs::read(path).unwrap_or_default());
        }
        Ok(())
    }

    pub fn hex(&self) -> String {
        let digest = self.0.clone().finalize();
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

/// Names use `/` everywhere, so every system gets the same hash
fn collect(folder: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let Some(name) = path.file_name() else { continue };
        let name = format!("{prefix}{}", name.to_string_lossy());
        if path.is_dir() {
            collect(&path, &format!("{name}/"), files)?;
        } else if name.ends_with(".toml") || name.ends_with(".model.json") {
            files.push((name, path));
        }
    }
    Ok(())
}
