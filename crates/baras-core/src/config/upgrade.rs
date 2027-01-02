//! Brings `config.toml` and the profile files up to `CONFIG_VERSION`. Each file says its own version, and none counts as
//! 0: a profile can be copied in from another computer, and a BARAS from before the versions drops the line on a save.
//!
//! A step must do no harm to settings it already converted: without a backup they are saved under their old version.

use super::app_config::write_config;
use super::error::ConfigError;
use super::{config_migrate, parsely_credentials, profile_store};
use baras_engine::shown;
use baras_types::{AppConfig, CONFIG_VERSION, OverlayProfile, OverlaySettings};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// The steps for what `config.toml` holds itself, one `if` per version. `raw` is the file as it was
pub(crate) fn upgrade_config(config: &mut AppConfig, raw: &toml::Table) {
    if config.config_version < 1 {
        if let Some(behavior) = config_migrate::legacy_behavior(raw) {
            config.overlay_behavior = behavior;
        }
        if config.light_theme && config.display.theme.is_empty() {
            config.display.theme = "light".into();
        }
        if config.hide_percentiles {
            config.parsely_percentiles = false;
        }
        config.parsely.migrate_legacy();
        for profile in &mut config.profiles {
            profile.settings.migrate_legacy();
        }
    }
    upgrade_settings(&mut config.overlay_settings, config.config_version);
}

/// The steps for overlay settings. The version stays as it is until the file may be written, see [`stamp`]
pub(crate) fn upgrade_settings(settings: &mut OverlaySettings, version: u32) {
    if version < 1 || settings.is_incomplete() {
        settings.migrate_legacy();
    }
}

pub(crate) fn is_outdated(config: &AppConfig, profiles_dir: &Path) -> bool {
    config.config_version < CONFIG_VERSION || profile_store::any_outdated(profiles_dir)
}

/// Only once the files as they were are backed up: unstamped files are converted again at the next start
pub(crate) fn stamp(config: &mut AppConfig, config_path: &Path, profiles_dir: &Path) -> Result<(), ConfigError> {
    let raise = |version: &mut u32| *version = CONFIG_VERSION.max(*version);
    config.profiles.iter_mut().for_each(|p| raise(&mut p.config_version));
    let is_newer = |p: &OverlayProfile| p.config_version > CONFIG_VERSION;
    for profile in config.profiles.iter().filter(|p| !is_newer(p)) {
        profile_store::write(profiles_dir, profile).map_err(ConfigError::Write)?;
    }
    if config.config_version < CONFIG_VERSION {
        raise(&mut config.config_version);
        write_config(config_path, config)?;
    }
    Ok(())
}

/// Copies `config.toml` and the profile files to a folder beside them. A copy that already holds the same is used again
pub(crate) fn back_up(config_path: &Path, profiles_dir: &Path) -> io::Result<PathBuf> {
    let files = files_to_keep(config_path, profiles_dir)?;
    let base = format!("settings-before-v{CONFIG_VERSION}");
    let mut dir = config_path.with_file_name(&base);
    let mut n = 1;
    while dir.exists() {
        if holds(&dir, &files) {
            return Ok(dir);
        }
        n += 1;
        dir = config_path.with_file_name(format!("{base} ({n})"));
    }
    // Under another name until it is complete
    let partial = config_path.with_file_name(format!("{base}.partial"));
    if partial.exists() {
        std::fs::remove_dir_all(&partial)?;
    }
    for (name, bytes) in &files {
        let path = partial.join(name);
        std::fs::create_dir_all(path.parent().unwrap_or(&partial))?;
        baras_engine::atomic_write::write_atomic(&path, bytes)?;
    }
    std::fs::rename(&partial, &dir)?;
    tracing::info!(to = %shown(&dir), files = files.len(), "Settings backed up before they are converted");
    Ok(dir)
}

fn holds(dir: &Path, files: &[(PathBuf, Vec<u8>)]) -> bool {
    files
        .iter()
        .all(|(name, bytes)| std::fs::read(dir.join(name)).is_ok_and(|kept| kept == *bytes))
}

/// By their path below the backup folder
fn files_to_keep(config_path: &Path, profiles_dir: &Path) -> io::Result<Vec<(PathBuf, Vec<u8>)>> {
    let mut files = Vec::new();
    if config_path.exists() {
        files.push(("config.toml".into(), without_credentials(std::fs::read(config_path)?)?));
    }
    let folder = PathBuf::from(profiles_dir.file_name().map_or("profiles".into(), OsString::from));
    for path in profile_store::files(profiles_dir)? {
        if let Some(name) = path.file_name() {
            files.push((folder.join(name), std::fs::read(&path)?));
        }
    }
    Ok(files)
}

/// The oldest files hold the Parsely password, which has a file of its own now
fn without_credentials(config: Vec<u8>) -> io::Result<Vec<u8>> {
    let table = std::str::from_utf8(&config)
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok());
    match table {
        Some(mut table) if parsely_credentials::in_config(&table) => {
            parsely_credentials::strip(&mut table);
            let text = toml::to_string_pretty(&table).map_err(io::Error::other)?;
            Ok(text.into_bytes())
        }
        _ => Ok(config),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfigExt;
    use crate::config::app_config::load_from;
    use std::collections::BTreeMap;

    const OLD_CONFIG: &str = r#"
log_directory = "/logs"
light_theme = true
hide_percentiles = true
active_profile_name = "Raid"

[parsely]
username = "me"
password = "secret"
"#;
    const OLD_PROFILE: &str = r#"
name = "Raid"

[settings]
metric_scaling_factor = 2.0
metric_font_scale = 1.5
"#;

    struct Folder {
        dir: tempfile::TempDir,
    }

    impl Folder {
        fn new(config: &str, profile: &str) -> Self {
            let folder = Self {
                dir: tempfile::tempdir().unwrap(),
            };
            std::fs::create_dir(folder.profiles()).unwrap();
            std::fs::write(folder.config(), config).unwrap();
            std::fs::write(folder.profiles().join("Raid.toml"), profile).unwrap();
            folder
        }

        fn config(&self) -> PathBuf {
            self.dir.path().join("config.toml")
        }

        fn profiles(&self) -> PathBuf {
            self.dir.path().join("profiles")
        }

        fn load(&self) -> AppConfig {
            load_from(&self.config(), &self.profiles())
        }

        fn files(&self) -> BTreeMap<PathBuf, String> {
            let mut files = BTreeMap::new();
            let mut dirs = vec![self.dir.path().to_path_buf()];
            while let Some(dir) = dirs.pop() {
                for entry in std::fs::read_dir(dir).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        dirs.push(path);
                    } else {
                        let name = path.strip_prefix(self.dir.path()).unwrap().to_path_buf();
                        files.insert(name, std::fs::read_to_string(&path).unwrap());
                    }
                }
            }
            files
        }
    }

    fn version_in(text: &str) -> Option<i64> {
        text.parse::<toml::Table>().unwrap().get("config_version")?.as_integer()
    }

    #[test]
    fn old_files_are_backed_up_and_converted_once() {
        let folder = Folder::new(OLD_CONFIG, OLD_PROFILE);
        let config = folder.load();
        assert_eq!(config.display.theme, "light");
        assert!(!config.parsely_percentiles);
        assert_eq!(config.parsely.password, "secret");
        assert_eq!(config.profiles.len(), 1);

        let files = folder.files();
        let now = Some(i64::from(CONFIG_VERSION));
        assert_eq!(version_in(&files[Path::new("config.toml")]), now);
        let profile = &files[Path::new("profiles/Raid.toml")];
        assert_eq!(version_in(profile), now);
        assert!(!profile.contains("metric_scaling_factor"));
        let backup = Path::new("settings-before-v1");
        assert_eq!(files[&backup.join("profiles/Raid.toml")], OLD_PROFILE);
        let kept = &files[&backup.join("config.toml")];
        assert!(kept.contains("light_theme") && !kept.contains("secret"));

        // A converted file is taken as it is: the old fields mean nothing in it
        let config = files[Path::new("config.toml")].replacen("log_dir", "hide_percentiles = true\nlog_dir", 1);
        let config = config.replace("parsely_percentiles = false", "parsely_percentiles = true");
        std::fs::write(folder.config(), &config).unwrap();
        assert!(folder.load().parsely_percentiles);
        let mut expected = files;
        expected.insert("config.toml".into(), config);
        assert_eq!(folder.files(), expected);
    }

    #[test]
    fn an_old_profile_copied_in_later_is_converted() {
        let folder = Folder::new(OLD_CONFIG, OLD_PROFILE);
        folder.load();
        let copied = OLD_PROFILE.replace("Raid", "Friend");
        std::fs::write(folder.profiles().join("Friend.toml"), &copied).unwrap();
        folder.load();
        let files = folder.files();
        let friend = &files[Path::new("profiles/Friend.toml")];
        assert_eq!(version_in(friend), Some(i64::from(CONFIG_VERSION)));
        assert_eq!(files[Path::new("settings-before-v1 (2)/profiles/Friend.toml")], copied);
        assert_eq!(files[Path::new("settings-before-v1/profiles/Raid.toml")], OLD_PROFILE);
    }

    #[test]
    fn files_of_a_newer_version_are_never_written() {
        let config = "config_version = 99\nlog_directory = \"/logs\"\nfrom_the_future = 1\n";
        let profile = "config_version = 99\nname = \"Raid\"\nfrom_the_future = 1\n\n[settings]\n";
        let folder = Folder::new(config, profile);
        let before = folder.files();
        let mut loaded = folder.load();
        assert_eq!(loaded.log_directory, "/logs");
        assert_eq!(loaded.profiles.len(), 1);
        loaded.alacrity_percent = 12.0;
        assert!(loaded.save_to(&folder.config(), &folder.profiles()).is_err());
        assert!(
            loaded
                .rename_profile("Raid", "Other".into(), &folder.profiles())
                .is_err()
        );
        loaded.overlay_settings.overlay_font_family = "changed".into();
        assert!(loaded.save_profile("Raid".into(), &folder.profiles()).is_err());
        assert_eq!(folder.files(), before);
        let told = crate::user_files::unreadable();
        for path in [folder.config(), folder.profiles().join("Raid.toml")] {
            let path = path.display().to_string();
            assert!(told.iter().any(|(m, _)| m.contains(&path) && m.contains("newer")));
        }
    }

    #[test]
    fn other_settings_are_saved_beside_a_newer_profile() {
        let profile = "config_version = 99\nname = \"Raid\"\nfrom_the_future = 1\n\n[settings]\n";
        let folder = Folder::new("log_directory = \"/logs\"\n", profile);
        let mut loaded = folder.load();
        loaded.alacrity_percent = 12.0;
        loaded.save_to(&folder.config(), &folder.profiles()).unwrap();
        assert_eq!(folder.load().alacrity_percent, 12.0);
        loaded.overlay_settings.overlay_font_family = "changed".into();
        assert!(loaded.save_to(&folder.config(), &folder.profiles()).is_err());
        assert_eq!(folder.files()[Path::new("profiles/Raid.toml")], profile);
    }

    #[test]
    fn without_a_backup_the_old_files_stay() {
        let config = OLD_CONFIG.replace("[parsely]\nusername = \"me\"\npassword = \"secret\"\n", "");
        let folder = Folder::new(&config, OLD_PROFILE);
        // In the way of the backup folder
        std::fs::write(folder.dir.path().join("settings-before-v1.partial"), "").unwrap();
        let before = folder.files();
        let loaded = folder.load();
        assert_eq!(loaded.display.theme, "light", "converted in memory");
        assert_eq!(loaded.config_version, 0);
        assert_eq!(folder.files(), before);
    }

    #[test]
    fn a_first_start_has_nothing_to_back_up() {
        let dir = tempfile::tempdir().unwrap();
        let config = load_from(&dir.path().join("config.toml"), &dir.path().join("profiles"));
        assert_eq!(config.config_version, CONFIG_VERSION);
        assert!(!dir.path().join("settings-before-v1").exists());
    }
}
