//! Application configuration
//!
//! This module re-exports shared types from baras-types and provides
//! platform-specific Default implementation and persistence for AppConfig.

use super::error::ConfigError;
use super::{environment, parsely_credentials, profile_store};
use baras_types::ProfileMatch;
use std::path::Path;

// Re-export all shared types
pub use baras_types::{
    AlertsOverlayConfig, AppConfig, BossHealthConfig, ChallengeColumns, ChallengeLayout, ChallengeOverlayConfig, Color,
    HotkeySettings, IconPosition, MAX_PROFILES, OverlayAppearanceConfig, OverlayPositionConfig, OverlayProfile,
    OverlaySettings, PersonalOverlayConfig, PersonalStat, PersonalStatCategory, RaidOverlaySettings,
    TimerOverlayConfig, overlay_colors,
};

// ─────────────────────────────────────────────────────────────────────────────
// Platform-Specific Defaults
// ─────────────────────────────────────────────────────────────────────────────

fn default_log_directory() -> String {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        dirs::document_dir()
            .map(|p| p.join("Star Wars - The Old Republic/CombatLogs"))
            .and_then(|p| p.to_str().map(String::from))
            .unwrap_or_default()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        const STEAM_ROOTS: [&str; 3] = [
            ".local/share/Steam",
            ".steam/steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        ];
        const PREFIX_LOGS: &str = "steamapps/compatdata/1286830/pfx/drive_c/users/steamuser/Documents/Star Wars - The Old Republic/CombatLogs";

        let Some(home) = dirs::home_dir() else {
            return String::new();
        };
        let candidates = STEAM_ROOTS.map(|root| home.join(root).join(PREFIX_LOGS));
        // Prefer an existing directory; fall back to the native Steam path
        candidates
            .iter()
            .find(|p| p.is_dir())
            .unwrap_or(&candidates[0])
            .to_str()
            .map(String::from)
            .unwrap_or_default()
    }
}

/// Write `cfg` as confy's TOML, atomically: a crash mid-save keeps the old
/// file instead of leaving a truncated one. Profiles and the live overlay
/// settings live in profile files, not here (unless moving them there failed). Parsely credentials
/// go to `.parsely` first, so they are never dropped from disk. Unchanged bytes skip the write.
pub fn write_config(path: &Path, cfg: &AppConfig) -> Result<(), ConfigError> {
    parsely_credentials::write(path, &cfg.parsely)?;
    let to_io = |e: toml::ser::Error| ConfigError::Write(std::io::Error::other(e));
    let mut table = toml::Table::try_from(cfg).map_err(to_io)?;
    parsely_credentials::strip(&mut table);
    environment::write(&mut table, cfg, path)?;
    if !cfg.profiles_pending_migration {
        table.remove("profiles");
        table.remove("overlay_settings");
    }
    let text = toml::to_string_pretty(&table).map_err(to_io)?;
    if std::fs::read(path).is_ok_and(|old| old == text.as_bytes()) {
        return Ok(());
    }
    crate::atomic_write::write_atomic(path, text.as_bytes()).map_err(ConfigError::Write)
}

// ─────────────────────────────────────────────────────────────────────────────
// AppConfig Extensions
// ─────────────────────────────────────────────────────────────────────────────

/// Extension trait for AppConfig persistence and profile management
pub trait AppConfigExt {
    fn load() -> Self;
    fn load_with_defaults() -> Self;
    fn save(self) -> Result<(), ConfigError>;
    /// Write `config.toml` and the active profile's file, each only when its bytes changed
    fn save_to(&mut self, config_path: &Path, profiles_dir: &Path) -> Result<(), ConfigError>;
    /// Write every profile whose file differs from memory
    fn write_profiles(&self, profiles_dir: &Path) -> Result<(), ConfigError>;
    fn save_profile(&mut self, name: String, profiles_dir: &Path) -> Result<(), &'static str>;
    fn load_profile(&mut self, name: &str) -> Result<(), &'static str>;
    /// Point the active profile at an existing one (the first) when it names none
    fn ensure_active_profile(&mut self);
    /// Write the live overlay settings into the active profile: toggles and
    /// moves save themselves, so a profile never lags behind what is on screen
    fn sync_active_profile(&mut self);
    fn delete_profile(&mut self, name: &str, profiles_dir: &Path) -> Result<(), &'static str>;
    fn rename_profile(&mut self, old_name: &str, new_name: String, profiles_dir: &Path) -> Result<(), &'static str>;
    fn set_profile_match(&mut self, name: &str, rule: ProfileMatch) -> Result<(), &'static str>;
    /// Point alacrity presets and profile conditions naming `old` at `new`
    /// (a character rename). True when something changed.
    fn rename_character(&mut self, old: &str, new: &str) -> bool;
    /// Make one profile the default; every other loses it
    fn set_default_profile(&mut self, name: &str) -> Result<(), &'static str>;
    fn active_profile(&self) -> Option<&OverlayProfile>;
    fn profile_names(&self) -> Vec<String>;
    /// No other profile has this name or one that lands in the same file
    fn is_profile_name_available(&self, name: &str) -> bool;
}

/// What the user reads when a profile file can't be written
fn write_error(e: &std::io::Error) -> &'static str {
    if e.kind() == std::io::ErrorKind::AlreadyExists {
        "The profiles folder already has a file by that name (unreadable or another profile's)"
    } else {
        "Failed to write the profile file"
    }
}

/// Two names share a profile file (case-insensitive file systems included)
fn same_file(a: &str, b: &str) -> bool {
    profile_store::file_name(a).eq_ignore_ascii_case(&profile_store::file_name(b))
}

impl AppConfigExt for AppConfig {
    fn load() -> Self {
        let path = crate::paths::config_file();
        // The file as written, for settings that moved out of their old place
        let mut raw: toml::Table = path
            .as_ref()
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|text| text.parse().ok())
            .unwrap_or_default();
        let mut config = match path.as_ref().map_err(|e| e.to_string()).and_then(|p| {
            confy::load_path::<Self>(p).map_err(|e| {
                // Back up the invalid config file so it isn't lost on next save
                if p.exists() {
                    let backup = p.with_extension("toml.bak");
                    match std::fs::copy(p, &backup) {
                        Err(e) => tracing::error!("Failed to back up config to {}: {e}", backup.display()),
                        Ok(_) => tracing::info!("Backed up invalid config to {}", backup.display()),
                    }
                }
                e.to_string()
            })
        }) {
            Ok(mut config) => {
                if let Some(fps) = super::config_migrate::legacy_overlay_fps(&raw) {
                    config.overlay_fps = fps;
                }
                if let Some(behavior) = super::config_migrate::legacy_behavior(&raw) {
                    config.overlay_behavior = behavior;
                }
                // confy returns Default (empty path) when the file doesn't exist yet
                if config.log_directory.is_empty() {
                    config.log_directory = default_log_directory();
                }
                if config.light_theme && config.display.theme.is_empty() {
                    config.display.theme = "light".into();
                }
                config.parsely.migrate_legacy();
                if let Ok(p) = &path {
                    parsely_credentials::load(&mut config.parsely, &raw, p);
                }
                config.overlay_settings.migrate_legacy();
                for profile in &mut config.profiles {
                    profile.settings.migrate_legacy();
                }
                config
            }
            Err(e) => {
                tracing::warn!("Failed to load config: {e}");
                // Nothing to migrate from a file we couldn't read
                raw.clear();
                Self::load_with_defaults()
            }
        };
        environment::load(&mut config);
        if let (Ok(config_path), Ok(dir)) = (&path, crate::paths::profiles_dir())
            && let Err(e) = super::config_migrate::load_profiles(&mut config, &raw, &dir, config_path)
        {
            tracing::error!("Failed to set up overlay profiles in {}: {e}", dir.display());
        }
        // One-time move of the Parsely credentials out of config.toml
        if let Ok(config_path) = &path
            && parsely_credentials::in_config(&raw)
            && let Err(e) = write_config(config_path, &config)
        {
            tracing::error!("Failed to move Parsely credentials out of config.toml: {e}");
        }
        config
    }

    /// Load with platform-specific defaults (used when no config file exists)
    fn load_with_defaults() -> Self {
        AppConfig::with_log_directory(default_log_directory())
    }

    fn save(mut self) -> Result<(), ConfigError> {
        let path = crate::paths::config_file().map_err(ConfigError::Save)?;
        let dir = crate::paths::profiles_dir().map_err(ConfigError::Save)?;
        self.save_to(&path, &dir)?;
        tracing::debug!("Configuration saved successfully");
        Ok(())
    }

    fn save_to(&mut self, config_path: &Path, profiles_dir: &Path) -> Result<(), ConfigError> {
        self.sync_active_profile();
        write_config(config_path, self)?;
        match self.active_profile() {
            Some(profile) => profile_store::write(profiles_dir, profile).map_err(ConfigError::Write),
            None => Ok(()),
        }
    }

    fn write_profiles(&self, profiles_dir: &Path) -> Result<(), ConfigError> {
        for profile in &self.profiles {
            profile_store::write(profiles_dir, profile).map_err(ConfigError::Write)?;
        }
        Ok(())
    }

    fn save_profile(&mut self, name: String, profiles_dir: &Path) -> Result<(), &'static str> {
        let settings = self.overlay_settings.clone();
        let index = match self.profiles.iter().position(|p| p.name == name) {
            Some(i) => {
                self.profiles[i].settings = settings;
                i
            }
            None => {
                if self.profiles.len() >= MAX_PROFILES {
                    return Err("Maximum number of profiles reached (12)");
                }
                if !self.is_profile_name_available(&name) {
                    return Err("A profile with that name already exists");
                }
                let mut profile = OverlayProfile::new(name.clone(), settings);
                profile.order = self.profiles.iter().map(|p| p.order + 1).max().unwrap_or(0);
                self.profiles.push(profile);
                self.profiles.len() - 1
            }
        };
        if let Err(e) = profile_store::write(profiles_dir, &self.profiles[index]) {
            tracing::error!("Failed to write profile '{name}': {e}");
            return Err(write_error(&e));
        }
        self.active_profile_name = Some(name);
        Ok(())
    }

    fn load_profile(&mut self, name: &str) -> Result<(), &'static str> {
        let profile = self
            .profiles
            .iter()
            .find(|p| p.name == name)
            .ok_or("Profile not found")?;
        self.overlay_settings = profile.settings.clone();
        self.active_profile_name = Some(name.to_string());
        Ok(())
    }

    fn ensure_active_profile(&mut self) {
        let active_exists = self
            .active_profile_name
            .as_deref()
            .is_some_and(|name| self.profiles.iter().any(|p| p.name == name));
        if !active_exists {
            self.active_profile_name = self.profiles.first().map(|p| p.name.clone());
        }
    }

    fn sync_active_profile(&mut self) {
        self.ensure_active_profile();
        if let Some(name) = self.active_profile_name.as_deref()
            && let Some(profile) = self.profiles.iter_mut().find(|p| p.name == name)
        {
            profile.settings = self.overlay_settings.clone();
        }
    }

    fn delete_profile(&mut self, name: &str, profiles_dir: &Path) -> Result<(), &'static str> {
        if self.profiles.len() <= 1 {
            return Err("The last profile can't be deleted");
        }
        let index = self
            .profiles
            .iter()
            .position(|p| p.name == name)
            .ok_or("Profile not found")?;
        if let Err(e) = profile_store::remove(profiles_dir, name) {
            tracing::error!("Failed to delete profile file for '{name}': {e}");
            return Err("Failed to delete the profile file");
        }
        let removed = self.profiles.remove(index);
        // The default passes to the first remaining profile
        if removed.is_default {
            self.profiles[0].is_default = true;
            if let Err(e) = profile_store::write(profiles_dir, &self.profiles[0]) {
                tracing::error!("Failed to write the new default profile: {e}");
            }
        }
        // Deleting the open profile leaves the live settings as they are, under the next one
        self.ensure_active_profile();
        Ok(())
    }

    fn rename_profile(&mut self, old_name: &str, new_name: String, profiles_dir: &Path) -> Result<(), &'static str> {
        let index = self
            .profiles
            .iter()
            .position(|p| p.name == old_name)
            .ok_or("Profile not found")?;
        if self
            .profiles
            .iter()
            .any(|p| p.name != old_name && same_file(&p.name, &new_name))
        {
            return Err("A profile with that name already exists");
        }
        // Rename the file first (handles case-only renames), then write the new name into it.
        // A file already at the new name (hand-made, unreadable) is never replaced.
        let old_path = profiles_dir.join(profile_store::file_name(old_name));
        let new_path = profiles_dir.join(profile_store::file_name(&new_name));
        if new_path.exists() && !same_file(old_name, &new_name) {
            return Err(write_error(&std::io::ErrorKind::AlreadyExists.into()));
        }
        if old_path.exists()
            && let Err(e) = std::fs::rename(&old_path, &new_path)
        {
            tracing::error!("Failed to rename profile file '{old_name}': {e}");
            return Err("Failed to rename the profile file");
        }
        let mut renamed = self.profiles[index].clone();
        renamed.name = new_name.clone();
        if let Err(e) = profile_store::write_over(profiles_dir, &renamed, Some(old_name)) {
            tracing::error!("Failed to write profile '{new_name}': {e}");
            return Err(write_error(&e));
        }
        self.profiles[index] = renamed;
        if self.active_profile_name.as_deref() == Some(old_name) {
            self.active_profile_name = Some(new_name);
        }
        Ok(())
    }

    fn set_profile_match(&mut self, name: &str, rule: ProfileMatch) -> Result<(), &'static str> {
        let profile = self
            .profiles
            .iter_mut()
            .find(|p| p.name == name)
            .ok_or("Profile not found")?;
        profile.match_rule = rule;
        Ok(())
    }

    fn rename_character(&mut self, old: &str, new: &str) -> bool {
        let mut changed = false;
        for i in 0..self.alacrity_presets.len() {
            let p = &self.alacrity_presets[i];
            // A preset already made for the new name wins
            if p.character.as_deref() == Some(old)
                && !self
                    .alacrity_presets
                    .iter()
                    .any(|o| o.discipline == p.discipline && o.character.as_deref() == Some(new))
            {
                self.alacrity_presets[i].character = Some(new.to_string());
                changed = true;
            }
        }
        for names in self.profiles.iter_mut().map(|p| &mut p.match_rule.characters) {
            let Some(at) = names.iter().position(|c| c.eq_ignore_ascii_case(old)) else {
                continue;
            };
            if names.iter().any(|c| c.eq_ignore_ascii_case(new)) {
                names.remove(at);
            } else {
                names[at] = new.to_string();
            }
            changed = true;
        }
        changed
    }

    fn set_default_profile(&mut self, name: &str) -> Result<(), &'static str> {
        if !self.profiles.iter().any(|p| p.name == name) {
            return Err("Profile not found");
        }
        for profile in &mut self.profiles {
            profile.is_default = profile.name == name;
        }
        Ok(())
    }

    fn active_profile(&self) -> Option<&OverlayProfile> {
        let name = self.active_profile_name.as_deref()?;
        self.profiles.iter().find(|p| p.name == name)
    }

    fn profile_names(&self) -> Vec<String> {
        self.profiles.iter().map(|p| p.name.clone()).collect()
    }

    fn is_profile_name_available(&self, name: &str) -> bool {
        !self.profiles.iter().any(|p| same_file(&p.name, name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AppConfig {
        let mut cfg = AppConfig::with_log_directory("/logs/CombatLogs".into());
        cfg.alacrity_percent = 4.5;
        cfg
    }

    fn as_json(cfg: &AppConfig) -> serde_json::Value {
        serde_json::to_value(cfg).unwrap()
    }

    #[test]
    fn character_rename_moves_presets_and_profile_conditions() {
        use baras_types::{AlacrityPreset, OverlayProfile};
        let preset = |discipline: &str, character: Option<&str>, alacrity_percent| AlacrityPreset {
            discipline: discipline.into(),
            character: character.map(str::to_string),
            alacrity_percent,
        };
        let mut cfg = sample();
        cfg.alacrity_presets = vec![
            preset("Madness", Some("Old"), 7.0),
            preset("Madness", None, 5.0),
            preset("Lightning", Some("Old"), 9.0),
            preset("Lightning", Some("New"), 8.0),
        ];
        let mut profile = OverlayProfile::new("Raid".into(), Default::default());
        profile.match_rule.characters = vec!["old".into(), "Other".into()];
        cfg.profiles = vec![profile];

        assert!(cfg.rename_character("Old", "New"));
        let who: Vec<_> = cfg.alacrity_presets.iter().map(|p| p.character.as_deref()).collect();
        assert_eq!(who, [Some("New"), None, Some("Old"), Some("New")]);
        assert_eq!(cfg.profiles[0].match_rule.characters, ["New", "Other"]);
        assert!(!cfg.rename_character("Old", "New"));
    }

    #[test]
    fn config_roundtrips_through_confy_format() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = sample();
        confy::store_path(&path, cfg.clone()).unwrap();
        let loaded: AppConfig = confy::load_path(&path).unwrap();
        assert_eq!(as_json(&loaded), as_json(&cfg));
    }

    #[test]
    fn config_written_by_us_loads_with_confy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = sample();
        write_config(&path, &cfg).unwrap();
        let loaded: AppConfig = confy::load_path(&path).unwrap();
        assert_eq!(as_json(&loaded), as_json(&cfg));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Profile operations on files
    // ─────────────────────────────────────────────────────────────────────────

    /// A, B, C on disk, A active and default
    fn with_profiles(dir: &Path) -> AppConfig {
        let mut cfg = sample();
        for (i, name) in ["A", "B", "C"].into_iter().enumerate() {
            let mut p = OverlayProfile::new(name.into(), OverlaySettings::default());
            p.order = i as u16;
            p.is_default = i == 0;
            profile_store::write(dir, &p).unwrap();
            cfg.profiles.push(p);
        }
        cfg.active_profile_name = Some("A".into());
        cfg
    }

    fn defaults(cfg: &AppConfig) -> Vec<&str> {
        cfg.profiles
            .iter()
            .filter(|p| p.is_default)
            .map(|p| p.name.as_str())
            .collect()
    }

    #[test]
    fn delete_default_passes_default_to_first() {
        let tmp = tempfile::tempdir().unwrap();
        let mut cfg = with_profiles(tmp.path());
        cfg.delete_profile("A", tmp.path()).unwrap();
        assert_eq!(defaults(&cfg), ["B"]);
        assert!(!tmp.path().join("A.toml").exists());
        assert!(
            profile_store::load_all(tmp.path())
                .iter()
                .find(|p| p.name == "B")
                .unwrap()
                .is_default
        );
    }

    #[test]
    fn set_default_is_exclusive() {
        let tmp = tempfile::tempdir().unwrap();
        let mut cfg = with_profiles(tmp.path());
        cfg.set_default_profile("C").unwrap();
        assert_eq!(defaults(&cfg), ["C"]);
        assert!(cfg.set_default_profile("Nope").is_err());
    }

    #[test]
    fn rename_moves_file() {
        let tmp = tempfile::tempdir().unwrap();
        let mut cfg = with_profiles(tmp.path());
        cfg.rename_profile("A", "Z".into(), tmp.path()).unwrap();
        assert!(!tmp.path().join("A.toml").exists());
        let z = profile_store::load_all(tmp.path())
            .into_iter()
            .find(|p| p.name == "Z")
            .unwrap();
        assert!(z.is_default);
        assert_eq!(cfg.active_profile_name.as_deref(), Some("Z"));
        // Names that land in the same file are duplicates
        cfg.rename_profile("B", "C?".into(), tmp.path()).unwrap();
        assert!(cfg.rename_profile("Z", "C_".into(), tmp.path()).is_err());
    }

    #[test]
    fn new_profile_goes_last() {
        let tmp = tempfile::tempdir().unwrap();
        let mut cfg = with_profiles(tmp.path());
        cfg.save_profile("D".into(), tmp.path()).unwrap();
        let d = profile_store::load_all(tmp.path())
            .into_iter()
            .find(|p| p.name == "D")
            .unwrap();
        assert_eq!(d.order, 3);
        assert!(!d.is_default);
        assert_eq!(cfg.active_profile_name.as_deref(), Some("D"));
    }

    #[test]
    fn save_writes_only_changed_files() {
        let tmp = tempfile::tempdir().unwrap();
        let config_path = tmp.path().join("config.toml");
        let mut cfg = with_profiles(tmp.path());
        cfg.save_to(&config_path, tmp.path()).unwrap();
        let mtime = |name: &str| std::fs::metadata(tmp.path().join(name)).unwrap().modified().unwrap();
        let (config_before, b_before) = (mtime("config.toml"), mtime("B.toml"));
        std::thread::sleep(std::time::Duration::from_millis(20));

        cfg.overlay_settings.overlay_font_family = "moved".into();
        cfg.save_to(&config_path, tmp.path()).unwrap();

        assert_eq!(mtime("config.toml"), config_before);
        assert_eq!(mtime("B.toml"), b_before);
        let a = profile_store::load_all(tmp.path())
            .into_iter()
            .find(|p| p.name == "A")
            .unwrap();
        assert_eq!(a.settings.overlay_font_family, "moved");
        let text = std::fs::read_to_string(&config_path).unwrap();
        assert!(!text.contains("[overlay_settings") && !text.contains("[[profiles"));
    }

    #[test]
    fn create_or_rename_onto_unreadable_file_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let mut cfg = with_profiles(tmp.path());
        std::fs::write(tmp.path().join("Raid.toml"), "garbage = [").unwrap();
        assert!(cfg.save_profile("Raid".into(), tmp.path()).is_err());
        assert!(cfg.rename_profile("B", "Raid".into(), tmp.path()).is_err());
        assert_eq!(std::fs::read(tmp.path().join("Raid.toml")).unwrap(), b"garbage = [");
        assert!(tmp.path().join("B.toml").exists());
        assert!(cfg.profiles.iter().any(|p| p.name == "B"));
    }

    /// A settings save read before an auto-switch must not put the old profile's layout into the new one
    #[test]
    fn stale_update_keeps_settings_of_switched_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let mut current = with_profiles(tmp.path());
        let mut stale = current.clone();
        stale.overlay_settings.overlay_font_family = "a-layout".into();
        current.profiles[1].settings.overlay_font_family = "b-layout".into();
        current.load_profile("B").unwrap();

        stale.keep_backend_owned(&current);
        stale.sync_active_profile();
        assert_eq!(stale.active_profile_name.as_deref(), Some("B"));
        assert_eq!(stale.overlay_settings.overlay_font_family, "b-layout");
        assert_eq!(stale.profiles[1].settings.overlay_font_family, "b-layout");
    }

    /// The context of the last auto-switch survives a restart, and a settings save can't drop it
    #[test]
    fn last_profile_context_persists_and_is_backend_owned() {
        use baras_types::{InstanceKind, ProfileContext, Role};
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        let mut cfg = with_profiles(tmp.path());
        let ctx = ProfileContext {
            character: "Kira".into(),
            instance: InstanceKind::Pvp,
            group_size: None,
            role: Role::Dps,
        };
        cfg.last_profile_context = Some(ctx.clone());
        write_config(&path, &cfg).unwrap();
        let loaded: AppConfig = confy::load_path(&path).unwrap();
        assert_eq!(loaded.last_profile_context.as_ref(), Some(&ctx));

        let mut stale = cfg.clone();
        stale.last_profile_context = None;
        stale.keep_backend_owned(&cfg);
        assert_eq!(stale.last_profile_context, Some(ctx));
    }
}
