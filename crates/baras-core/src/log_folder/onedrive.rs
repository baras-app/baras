//! Whether the log folder sits inside a OneDrive-synced folder (Windows
//! backs up Documents to OneDrive by default on many PCs).

use std::path::{Path, PathBuf};

/// OneDrive's synced folders, from the variables the OneDrive client sets.
/// Empty off Windows, except in debug builds so the note can be checked
/// elsewhere (`OneDrive=$HOME/Documents just dev`).
pub fn onedrive_roots() -> Vec<PathBuf> {
    if !cfg!(windows) && !cfg!(debug_assertions) {
        return Vec::new();
    }
    ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(std::env::var_os)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Whole path components, case-insensitive (Windows paths)
pub fn is_under_onedrive(path: &Path, roots: &[PathBuf]) -> bool {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let path = lower(path);
    roots.iter().any(|root| path.starts_with(lower(root)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots(r: &[&str]) -> Vec<PathBuf> {
        r.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn is_under_onedrive_follows_the_configured_roots() {
        let one = roots(&["/Users/a/OneDrive"]);
        let two = roots(&["/Users/a/OneDrive - Work", "/Users/a/OneDrive"]);
        let no_roots: Vec<PathBuf> = Vec::new();
        let cases = [
            ("/Users/a/OneDrive/Documents/Synced", &one, true),
            ("/Users/a/onedrive/Documents/SWTOR/CombatLogs", &one, true),
            ("/Users/a/OneDrive", &one, true),
            ("/Users/a/OneDriveX/Documents", &one, false),
            ("/Users/a/Documents", &one, false),
            ("/Users/a/OneDrive - Work/Docs", &two, true),
            ("/Users/a/OneDrive/Documents", &no_roots, false),
        ];
        for (path, configured, expected) in cases {
            assert_eq!(is_under_onedrive(Path::new(path), configured), expected, "{path}");
        }
    }
}
