use super::upgrade::upgrade_settings;
use crate::user_files;
use baras_engine::shown;
use baras_types::{CONFIG_VERSION, OverlayProfile};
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

/// The profile files of a folder, in no order; none without the folder
pub(crate) fn files(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "toml") {
            files.push(path);
        }
    }
    Ok(files)
}

pub(crate) fn any_outdated(dir: &Path) -> bool {
    let files = files(dir).unwrap_or_default();
    files
        .iter()
        .any(|path| read_profile(path).is_ok_and(|p| p.config_version < CONFIG_VERSION))
}

/// For comparing with a loaded profile, which got its missing settings and may have lost or gained the default mark
fn as_loaded(profile: &OverlayProfile, is_default: bool) -> Option<toml::Table> {
    let mut profile = profile.clone();
    upgrade_settings(&mut profile.settings, profile.config_version);
    profile.is_default = is_default;
    toml::Table::try_from(profile).ok()
}

fn is_newer(profile: &OverlayProfile) -> bool {
    profile.config_version > CONFIG_VERSION
}

fn read_profile(path: &Path) -> Result<OverlayProfile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    toml::from_str(&text).map_err(|e| e.to_string())
}

/// Unparsable files are skipped and left alone. Each profile ends up in the file its name maps to: a copied
/// file gets a free name (" (2)"), a file renamed by hand moves back.
pub(crate) fn load_all(dir: &Path) -> Vec<OverlayProfile> {
    let files = files(dir).unwrap_or_else(|e| {
        crate::paths::warn_unless_missing(dir, &e);
        Vec::new()
    });
    let mut parsed: Vec<(PathBuf, OverlayProfile)> = files
        .into_iter()
        .filter_map(|path| match read_profile(&path) {
            Ok(profile) => Some((path, profile)),
            Err(e) => {
                user_files::mark_unreadable(&path, e);
                None
            }
        })
        .collect();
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
            let moved = std::fs::rename(&path, &target).and_then(|()| match is_newer(&profile) {
                true => Ok(()),
                false => write_over(dir, &profile, None),
            });
            match moved {
                Ok(()) => {
                    tracing::info!(profile = %profile.name, from = %shown(&path), to = %canonical, "Profile file moved to the name of its profile")
                }
                Err(e) => {
                    tracing::warn!(path = %shown(&path), error = %e, "Profile file not moved to the name of its profile")
                }
            }
        }
        if is_newer(&profile) {
            user_files::mark_newer(&dir.join(&canonical), profile.config_version);
        }
        taken.push(canonical.to_lowercase());
        upgrade_settings(&mut profile.settings, profile.config_version);
        profiles.push(profile);
    }
    profiles
}

/// Skipped when the file already holds these bytes. Refuses to replace a file holding another profile or
/// that doesn't parse (`AlreadyExists`), and one of a newer BARAS (`Unsupported`).
pub(crate) fn write(dir: &Path, profile: &OverlayProfile) -> io::Result<()> {
    write_over(dir, profile, Some(&profile.name))
}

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
        if let Some(newer) = holder.as_ref().filter(|h| is_newer(h)) {
            // Any settings save writes the open profile too: only a change to it is refused
            if as_loaded(newer, profile.is_default) == as_loaded(profile, profile.is_default) {
                return Ok(());
            }
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("{} was saved by a newer version of BARAS", shown(&path)),
            ));
        }
        let ours = holder.is_some_and(|h| previous.is_none_or(|prev| h.name == prev || h.name == profile.name));
        if !ours {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} holds another or unreadable profile", shown(&path)),
            ));
        }
    }
    std::fs::create_dir_all(dir)?;
    baras_engine::atomic_write::write_atomic(&path, text.as_bytes())
}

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
