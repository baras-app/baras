//! One TOML file per overlay profile, in `profiles/` next to `config.toml`

use baras_types::OverlayProfile;
use std::io;
use std::path::{Path, PathBuf};

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// File name of a profile: characters no file system accepts become `_`.
/// Two names that sanitize alike share a file, so callers treat them as duplicates.
pub fn file_name(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = replaced.trim_matches(|c| c == '.' || c == ' ');
    let reserved = RESERVED
        .iter()
        .any(|r| stem.split('.').next().is_some_and(|s| s.eq_ignore_ascii_case(r)));
    if stem.is_empty() || reserved {
        "profile.toml".to_string()
    } else {
        format!("{stem}.toml")
    }
}

fn read_profile(path: &Path) -> Result<OverlayProfile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    toml::from_str(&text).map_err(|e| e.to_string())
}

/// Every readable profile in `dir`, by `order`. A file that doesn't parse is skipped and left alone.
/// Each profile ends up in the file its name maps to: a copied file gets a free name (" (2)"), a file
/// renamed by hand moves back to its profile's name.
pub(crate) fn load_all(dir: &Path) -> Vec<OverlayProfile> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut parsed: Vec<(PathBuf, OverlayProfile)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "toml"))
        .filter_map(|path| match read_profile(&path) {
            Ok(profile) => Some((path, profile)),
            Err(e) => {
                tracing::warn!("Skipping unreadable profile {}: {e}", path.display());
                None
            }
        })
        .collect();
    // Equal names: the file already at that name keeps it
    let misplaced = |path: &Path, p: &OverlayProfile| {
        path.file_name()
            .is_none_or(|f| !f.to_string_lossy().eq_ignore_ascii_case(&file_name(&p.name)))
    };
    parsed.sort_by(|(pa, a), (pb, b)| {
        (a.order, &a.name, misplaced(pa, a), pa).cmp(&(b.order, &b.name, misplaced(pb, b), pb))
    });

    let mut taken: Vec<String> = Vec::new();
    let mut profiles = Vec::with_capacity(parsed.len());
    for (path, mut profile) in parsed {
        let own = path
            .file_name()
            .map(|f| f.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let free = |name: &str| {
            let file = file_name(name).to_lowercase();
            !taken.contains(&file) && (file == own || !dir.join(file_name(name)).exists())
        };
        if !free(&profile.name) {
            let base = profile.name.clone();
            profile.name = (2..).map(|n| format!("{base} ({n})")).find(|n| free(n)).unwrap_or(base);
        }
        let canonical = file_name(&profile.name);
        if canonical.to_lowercase() != own {
            let target = dir.join(&canonical);
            let moved = std::fs::rename(&path, &target).and_then(|()| write_over(dir, &profile, None));
            match moved {
                Ok(()) => tracing::info!(
                    "Moved profile '{}' from {} to {canonical}",
                    profile.name,
                    path.display()
                ),
                Err(e) => tracing::warn!("Failed to move profile file {}: {e}", path.display()),
            }
        }
        taken.push(canonical.to_lowercase());
        profile.settings.migrate_legacy();
        profiles.push(profile);
    }
    profiles
}

/// Write a profile to its file, unless the file already holds exactly these bytes. Refuses to
/// replace a file that holds another profile or doesn't parse (`AlreadyExists`).
pub(crate) fn write(dir: &Path, profile: &OverlayProfile) -> io::Result<()> {
    write_over(dir, profile, Some(&profile.name))
}

/// `write`, where the file may hold the profile under `previous` (a rename); `None` = any profile
pub(crate) fn write_over(dir: &Path, profile: &OverlayProfile, previous: Option<&str>) -> io::Result<()> {
    let text = toml::to_string_pretty(profile).map_err(io::Error::other)?;
    let path = dir.join(file_name(&profile.name));
    if let Ok(old) = std::fs::read(&path) {
        if old == text.as_bytes() {
            return Ok(());
        }
        let holder = std::str::from_utf8(&old)
            .ok()
            .and_then(|t| toml::from_str::<OverlayProfile>(t).ok());
        let ours = holder.is_some_and(|h| previous.is_none_or(|prev| h.name == prev || h.name == profile.name));
        if !ours {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} holds another or unreadable profile", path.display()),
            ));
        }
    }
    std::fs::create_dir_all(dir)?;
    crate::atomic_write::write_atomic(&path, text.as_bytes())
}

/// Delete a profile's file; a file that is already gone is fine.
pub fn remove(dir: &Path, name: &str) -> io::Result<()> {
    match std::fs::remove_file(dir.join(file_name(name))) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use baras_types::{InstanceKind, OverlaySettings, ProfileMatch, Role};

    fn profile(name: &str, order: u16) -> OverlayProfile {
        let mut p = OverlayProfile::new(name.to_string(), OverlaySettings::default());
        p.order = order;
        p
    }

    #[test]
    fn round_trip_keeps_match_default_and_order() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = profile("Healer 16m", 4);
        p.is_default = true;
        p.match_rule = ProfileMatch {
            instances: vec![InstanceKind::Operation],
            group_sizes: vec![16],
            roles: vec![Role::Healer],
            ..Default::default()
        };
        write(dir.path(), &p).unwrap();
        let loaded = load_all(dir.path());
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "Healer 16m");
        assert_eq!(loaded[0].match_rule, p.match_rule);
        assert!(loaded[0].is_default);
        assert_eq!(loaded[0].order, 4);
    }

    #[test]
    fn load_all_sorts_by_order() {
        let dir = tempfile::tempdir().unwrap();
        for (name, order) in [("A", 2), ("B", 0), ("C", 1)] {
            write(dir.path(), &profile(name, order)).unwrap();
        }
        let names: Vec<_> = load_all(dir.path()).into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["B", "C", "A"]);
    }

    #[test]
    fn file_name_sanitizes() {
        assert_eq!(file_name("PvP / Arena"), "PvP _ Arena.toml");
        let dots = file_name("..x.");
        assert!(
            !dots.starts_with('.') && !dots.trim_end_matches(".toml").ends_with('.'),
            "{dots}"
        );
        assert_eq!(file_name("CON"), "profile.toml");
        assert_eq!(file_name(" .. "), "profile.toml");
        for name in ["a/b", "a\\b", "..", "x:y*z?\"<>|"] {
            let f = file_name(name);
            assert!(!f.contains('/') && !f.contains('\\') && f != "..toml", "{f}");
        }
    }

    #[test]
    fn corrupt_file_is_skipped_not_touched() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad.toml");
        std::fs::write(&bad, "garbage = [").unwrap();
        write(dir.path(), &profile("Good", 0)).unwrap();
        let loaded = load_all(dir.path());
        assert_eq!(loaded.len(), 1);
        assert_eq!(std::fs::read(&bad).unwrap(), b"garbage = [");
    }

    #[test]
    fn unchanged_write_does_not_touch_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = profile("Same", 0);
        write(dir.path(), &p).unwrap();
        let path = dir.path().join(file_name("Same"));
        let before = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        write(dir.path(), &p).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), before);
    }

    #[test]
    fn remove_missing_file_is_ok() {
        let dir = tempfile::tempdir().unwrap();
        remove(dir.path(), "Nope").unwrap();
    }

    #[test]
    fn write_refuses_to_replace_unreadable_file() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("Raid.toml");
        std::fs::write(&bad, "garbage = [").unwrap();
        let err = write(dir.path(), &profile("Raid", 0)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&bad).unwrap(), b"garbage = [");
    }

    #[test]
    fn copied_file_loads_under_its_own_name() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), &profile("Raid", 0)).unwrap();
        std::fs::copy(dir.path().join("Raid.toml"), dir.path().join("Raid copy.toml")).unwrap();
        let names: Vec<_> = load_all(dir.path()).into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["Raid", "Raid (2)"]);
        assert!(dir.path().join("Raid (2).toml").exists());
        assert!(!dir.path().join("Raid copy.toml").exists());
        // Stable on the next load
        assert_eq!(load_all(dir.path()).len(), 2);
    }

    #[test]
    fn renamed_file_moves_back_to_its_profile_name() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), &profile("Raid", 0)).unwrap();
        std::fs::rename(dir.path().join("Raid.toml"), dir.path().join("raid16.toml")).unwrap();
        let loaded = load_all(dir.path());
        assert_eq!(loaded.len(), 1);
        assert!(dir.path().join("Raid.toml").exists());
        assert!(!dir.path().join("raid16.toml").exists());
    }
}
