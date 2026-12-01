//! Application configuration
//!
//! This module re-exports shared types from baras-types and provides
//! platform-specific Default implementation and persistence for AppConfig.

use super::error::ConfigError;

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
/// file instead of leaving a truncated one
pub fn write_config(path: &std::path::Path, cfg: &AppConfig) -> Result<(), ConfigError> {
    let text = toml::to_string_pretty(cfg).map_err(|e| ConfigError::Write(std::io::Error::other(e)))?;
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
    fn save_profile(&mut self, name: String) -> Result<(), &'static str>;
    fn load_profile(&mut self, name: &str) -> Result<(), &'static str>;
    /// Point the active profile at an existing one (the first) when it names none
    fn ensure_active_profile(&mut self);
    /// Write the live overlay settings into the active profile: toggles and
    /// moves save themselves, so a profile never lags behind what is on screen
    fn sync_active_profile(&mut self);
    fn delete_profile(&mut self, name: &str) -> Result<(), &'static str>;
    fn rename_profile(&mut self, old_name: &str, new_name: String) -> Result<(), &'static str>;
    fn profile_names(&self) -> Vec<String>;
    fn is_profile_name_available(&self, name: &str) -> bool;
}

/// Settings as stored in a profile: behavioral flags reset to defaults
/// since they are independent of profiles.
fn profile_snapshot(settings: &OverlaySettings) -> OverlaySettings {
    let mut snapshot = settings.clone();
    snapshot.overlays_visible = true;
    snapshot.hide_when_not_live = false;
    snapshot.hide_during_conversations = false;
    snapshot
}

impl AppConfigExt for AppConfig {
    fn load() -> Self {
        match crate::paths::config_file().and_then(confy::load_path::<Self>) {
            Ok(mut config) => {
                // confy returns Default (empty path) when the file doesn't exist yet
                if config.log_directory.is_empty() {
                    config.log_directory = default_log_directory();
                }
                if config.light_theme && config.display.theme.is_empty() {
                    config.display.theme = "light".into();
                }
                config.parsely.migrate_legacy();
                config.overlay_settings.migrate_legacy();
                for profile in &mut config.profiles {
                    profile.settings.migrate_legacy();
                }
                config.ensure_active_profile();
                config
            }
            Err(e) => {
                tracing::warn!("Failed to load config: {e}");

                // Back up the invalid config file so it isn't lost on next save
                if let Ok(path) = crate::paths::config_file()
                    && path.exists()
                {
                    let backup = path.with_extension("toml.bak");
                    if let Err(e) = std::fs::copy(&path, &backup) {
                        tracing::error!("Failed to back up config to {}: {e}", backup.display());
                    } else {
                        tracing::info!("Backed up invalid config to {}", backup.display());
                    }
                }

                Self::load_with_defaults()
            }
        }
    }

    /// Load with platform-specific defaults (used when no config file exists)
    fn load_with_defaults() -> Self {
        AppConfig::with_log_directory(default_log_directory())
    }

    fn save(self) -> Result<(), ConfigError> {
        let path = crate::paths::config_file().map_err(ConfigError::Save)?;
        write_config(&path, &self)?;
        tracing::debug!("Configuration saved successfully");
        Ok(())
    }

    fn save_profile(&mut self, name: String) -> Result<(), &'static str> {
        let settings_to_save = profile_snapshot(&self.overlay_settings);

        // Check if profile already exists (update case)
        if let Some(profile) = self.profiles.iter_mut().find(|p| p.name == name) {
            profile.settings = settings_to_save;
            self.active_profile_name = Some(name);
            return Ok(());
        }

        // New profile - check limit
        if self.profiles.len() >= MAX_PROFILES {
            return Err("Maximum number of profiles reached (12)");
        }

        self.profiles.push(OverlayProfile::new(name.clone(), settings_to_save));
        self.active_profile_name = Some(name);
        Ok(())
    }

    fn load_profile(&mut self, name: &str) -> Result<(), &'static str> {
        let profile = self
            .profiles
            .iter()
            .find(|p| p.name == name)
            .ok_or("Profile not found")?;

        // Preserve behavioral state - these are independent of profiles
        let was_visible = self.overlay_settings.overlays_visible;
        let was_hide_not_live = self.overlay_settings.hide_when_not_live;
        let was_hide_conversations = self.overlay_settings.hide_during_conversations;
        self.overlay_settings = profile.settings.clone();
        self.overlay_settings.overlays_visible = was_visible;
        self.overlay_settings.hide_when_not_live = was_hide_not_live;
        self.overlay_settings.hide_during_conversations = was_hide_conversations;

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
        let snapshot = profile_snapshot(&self.overlay_settings);
        if let Some(name) = self.active_profile_name.as_deref()
            && let Some(profile) = self.profiles.iter_mut().find(|p| p.name == name)
        {
            profile.settings = snapshot;
        }
    }

    fn delete_profile(&mut self, name: &str) -> Result<(), &'static str> {
        if self.profiles.len() <= 1 {
            return Err("The last profile can't be deleted");
        }
        let len_before = self.profiles.len();
        self.profiles.retain(|p| p.name != name);
        if self.profiles.len() == len_before {
            return Err("Profile not found");
        }
        // Deleting the open profile leaves the live settings as they are, under the next one
        self.ensure_active_profile();
        // Clear any role defaults pointing to this profile
        self.default_profile_per_role.retain(|_, v| v != name);
        Ok(())
    }

    fn rename_profile(&mut self, old_name: &str, new_name: String) -> Result<(), &'static str> {
        if self.profiles.iter().any(|p| p.name == new_name) {
            return Err("A profile with that name already exists");
        }

        let profile = self
            .profiles
            .iter_mut()
            .find(|p| p.name == old_name)
            .ok_or("Profile not found")?;
        profile.name = new_name.clone();

        if self.active_profile_name.as_deref() == Some(old_name) {
            self.active_profile_name = Some(new_name.clone());
        }
        // Update any role defaults pointing to the old name
        for value in self.default_profile_per_role.values_mut() {
            if value == old_name {
                *value = new_name.clone();
            }
        }
        Ok(())
    }

    fn profile_names(&self) -> Vec<String> {
        self.profiles.iter().map(|p| p.name.clone()).collect()
    }

    fn is_profile_name_available(&self, name: &str) -> bool {
        !self.profiles.iter().any(|p| p.name == name)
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
}
