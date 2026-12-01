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

/// True when `path` is one of `roots` or inside one, comparing whole path
/// components without regard to case (Windows paths are case-insensitive)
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
    fn onedrive_prefix_match_case_insensitive() {
        let r = roots(&["/Users/a/OneDrive"]);
        assert!(is_under_onedrive(
            Path::new("/Users/a/onedrive/Documents/SWTOR/CombatLogs"),
            &r
        ));
        assert!(is_under_onedrive(Path::new("/Users/a/OneDrive"), &r));
    }

    #[test]
    fn onedrive_no_roots_false() {
        assert!(!is_under_onedrive(Path::new("/Users/a/OneDrive/Documents"), &[]));
    }

    #[test]
    fn onedrive_sibling_folder_not_matched() {
        let r = roots(&["/Users/a/OneDrive"]);
        assert!(!is_under_onedrive(Path::new("/Users/a/OneDriveX/Documents"), &r));
        assert!(!is_under_onedrive(Path::new("/Users/a/Documents"), &r));
    }

    #[test]
    fn onedrive_any_of_several_roots() {
        let r = roots(&["/Users/a/OneDrive - Work", "/Users/a/OneDrive"]);
        assert!(is_under_onedrive(Path::new("/Users/a/OneDrive - Work/Docs"), &r));
    }
}
