//! One-time moves of settings out of their old places in `config.toml`

use super::config::{AppConfigExt, write_config};
use super::error::ConfigError;
use super::profile_store;
use baras_types::{AppConfig, MAX_PROFILES, OverlayBehavior, OverlayProfile, OverlaySettings, Role};
use std::path::Path;

const BACKUP_NAME: &str = "config.toml.pre-profiles.bak";
const DEFAULT_PROFILE: &str = "Default";

/// The visibility flags from their old home in `overlay_settings`; `None` once `overlay_behavior` exists.
pub(crate) fn legacy_behavior(raw: &toml::Table) -> Option<OverlayBehavior> {
    if raw.contains_key("overlay_behavior") {
        return None;
    }
    let old = raw.get("overlay_settings")?.as_table()?;
    let flag = |key: &str, default: bool| old.get(key).and_then(toml::Value::as_bool).unwrap_or(default);
    Some(OverlayBehavior {
        overlays_visible: flag("overlays_visible", true),
        hide_when_not_live: flag("hide_when_not_live", false),
        hide_during_conversations: flag("hide_during_conversations", false),
        ..OverlayBehavior::default()
    })
}

/// Animations and the icon wipe were saved per profile: the open profile's values become the
/// app-wide ones, once (`overlay_behavior` holds them from the next save on)
pub(crate) fn legacy_overlay_effects(config: &mut AppConfig, raw: &toml::Table) {
    let saved = |key: &str| {
        raw.get("overlay_behavior")
            .and_then(toml::Value::as_table)
            .is_some_and(|t| t.contains_key(key))
    };
    let live = &config.overlay_settings;
    let (animations, icon_wipe) = (live.legacy_animations, live.legacy_icon_wipe);
    let behavior = &mut config.overlay_behavior;
    if !saved("animations")
        && let Some(on) = animations
    {
        behavior.animations = on;
    }
    if !saved("icon_wipe")
        && let Some(on) = icon_wipe
    {
        behavior.icon_wipe = on;
    }
}

/// Fill `config.profiles` from the profile files, migrating them out of `config.toml` first when it
/// still holds them. Leaves at least one profile, exactly one default, and the live overlay settings
/// taken from the active profile. When the migration fails the profiles from `config.toml` stay in
/// memory and `profiles_pending_migration` keeps them in `config.toml` on every save this session.
pub(crate) fn load_profiles(
    config: &mut AppConfig,
    raw: &toml::Table,
    dir: &Path,
    config_path: &Path,
) -> Result<(), ConfigError> {
    let mut result = if raw.contains_key("profiles") || raw.contains_key("overlay_settings") {
        migrate(config, raw, dir, config_path)
    } else {
        config.profiles = profile_store::load_all(dir);
        Ok(())
    };
    config.profiles_pending_migration = result.is_err();
    if config.profiles.is_empty() {
        // An unreadable file may already hold the name: take the next free one, never replace it
        let mut profile = OverlayProfile::new(DEFAULT_PROFILE.into(), OverlaySettings::default());
        profile.is_default = true;
        if result.is_ok() {
            for n in 2..=MAX_PROFILES + 1 {
                match profile_store::write(dir, &profile) {
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        profile.name = format!("{DEFAULT_PROFILE} ({n})");
                    }
                    written => {
                        result = written.map_err(ConfigError::Write);
                        break;
                    }
                }
            }
        }
        config.profiles.push(profile);
    }
    ensure_one_default(&mut config.profiles);
    config.ensure_active_profile();
    if config.profiles_pending_migration {
        // The live settings are the newest copy of the open profile
        config.sync_active_profile();
    } else if let Some(profile) = config.active_profile() {
        config.overlay_settings = profile.settings.clone();
    }
    result
}

/// No default → the first profile; several (hand-edited files) → the first of them
fn ensure_one_default(profiles: &mut [OverlayProfile]) {
    let first = profiles.iter().position(|p| p.is_default).unwrap_or(0);
    for (i, profile) in profiles.iter_mut().enumerate() {
        profile.is_default = i == first;
    }
}

/// Move profiles and the live overlay settings out of `config.toml` into one file per profile.
/// `config.toml` is backed up first and rewritten only once every profile file is written.
pub fn migrate(config: &mut AppConfig, raw: &toml::Table, dir: &Path, config_path: &Path) -> Result<(), ConfigError> {
    let backup = config_path.with_file_name(BACKUP_NAME);
    std::fs::copy(config_path, &backup).map_err(ConfigError::Write)?;

    let role_defaults: Vec<(Role, &str)> = raw
        .get("default_profile_per_role")
        .and_then(toml::Value::as_table)
        .map(|map| {
            map.iter()
                .filter_map(|(role, name)| Some((toml::Value::from(role.as_str()).try_into().ok()?, name.as_str()?)))
                .collect()
        })
        .unwrap_or_default();

    let mut profiles = config.profiles.clone();
    if profiles.is_empty() {
        profiles.push(OverlayProfile::new(
            DEFAULT_PROFILE.into(),
            config.overlay_settings.clone(),
        ));
    }
    let active = config
        .active_profile_name
        .clone()
        .filter(|name| profiles.iter().any(|p| &p.name == name))
        .unwrap_or_else(|| profiles[0].name.clone());

    for (i, profile) in profiles.iter_mut().enumerate() {
        profile.order = i as u16;
        profile.is_default = profile.name == active;
        if profile.is_default {
            // The live settings are the newest copy of the open profile
            profile.settings = config.overlay_settings.clone();
        }
        for (role, name) in &role_defaults {
            if *name == profile.name && !profile.match_rule.roles.contains(role) {
                profile.match_rule.roles.push(*role);
            }
        }
    }
    // Names that land in the same file would overwrite each other: suffix the later ones
    let active_index = profiles.iter().position(|p| p.name == active);
    for i in 1..profiles.len() {
        let taken = |name: &str, profiles: &[OverlayProfile]| {
            let file = profile_store::file_name(name).to_ascii_lowercase();
            profiles[..i]
                .iter()
                .any(|p| profile_store::file_name(&p.name).to_ascii_lowercase() == file)
        };
        if taken(&profiles[i].name, &profiles) {
            let base = profiles[i].name.clone();
            let name = (2..)
                .map(|n| format!("{base} ({n})"))
                .find(|n| !taken(n, &profiles))
                .unwrap_or(base);
            profiles[i].name = name;
        }
    }

    for profile in &profiles {
        profile_store::write(dir, profile).map_err(ConfigError::Write)?;
    }

    config.active_profile_name = active_index.map(|i| profiles[i].name.clone());
    config.profiles = profiles;
    write_config(config_path, config)?;
    tracing::info!(
        "Moved overlay profiles to {} (backup: {})",
        dir.display(),
        backup.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_behavior_reads_old_flags() {
        let raw: toml::Table =
            toml::from_str("[overlay_settings]\nhide_when_not_live = true\noverlays_visible = false\n").unwrap();
        assert_eq!(
            legacy_behavior(&raw),
            Some(OverlayBehavior {
                overlays_visible: false,
                hide_when_not_live: true,
                ..OverlayBehavior::default()
            })
        );
        let migrated: toml::Table = toml::from_str("[overlay_behavior]\noverlays_visible = true\n").unwrap();
        assert_eq!(legacy_behavior(&migrated), None);
    }

    #[test]
    fn open_profile_effects_become_app_wide_once() {
        let mut cfg = AppConfig::with_log_directory("/logs".into());
        cfg.overlay_settings = toml::from_str("animations = true\nicon_wipe = false\n").unwrap();
        legacy_overlay_effects(&mut cfg, &toml::Table::new());
        assert!(cfg.overlay_behavior.animations && !cfg.overlay_behavior.icon_wipe);

        // Once saved app-wide, a profile's old value is ignored
        let saved: toml::Table = toml::from_str("[overlay_behavior]\nanimations = false\nicon_wipe = true\n").unwrap();
        cfg.overlay_behavior = toml::from_str("animations = false\nicon_wipe = true\n").unwrap();
        legacy_overlay_effects(&mut cfg, &saved);
        assert!(!cfg.overlay_behavior.animations && cfg.overlay_behavior.icon_wipe);
        // And the per-profile copy is never written back
        assert!(!toml::to_string(&cfg.overlay_settings).unwrap().contains("animations"));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Migration of profiles out of config.toml
    // ─────────────────────────────────────────────────────────────────────────

    use crate::context::profile_store;
    use baras_types::{AppConfig, OverlayProfile, OverlaySettings, Role};
    use std::path::{Path, PathBuf};

    fn settings_with_font(font: &str) -> OverlaySettings {
        let mut s = OverlaySettings::default();
        s.overlay_font_family = font.into();
        s
    }

    /// A pre-migration config.toml: profiles and live settings inline
    fn old_config(
        dir: &Path,
        profiles: &[(&str, &str)],
        active: Option<&str>,
        live_font: &str,
        extra: &str,
    ) -> PathBuf {
        let mut cfg = AppConfig::with_log_directory("/logs".into());
        cfg.profiles = profiles
            .iter()
            .map(|(n, f)| OverlayProfile::new(n.to_string(), settings_with_font(f)))
            .collect();
        cfg.active_profile_name = active.map(String::from);
        cfg.overlay_settings = settings_with_font(live_font);
        let path = dir.join("config.toml");
        std::fs::write(&path, format!("{}\n{extra}", toml::to_string_pretty(&cfg).unwrap())).unwrap();
        path
    }

    fn run(config_path: &Path, profiles_dir: &Path) -> (AppConfig, Result<(), ConfigError>) {
        let text = std::fs::read_to_string(config_path).unwrap();
        let raw: toml::Table = text.parse().unwrap();
        let mut config: AppConfig = toml::from_str(&text).unwrap();
        let result = load_profiles(&mut config, &raw, profiles_dir, config_path);
        (config, result)
    }

    fn top_keys(path: &Path) -> toml::Table {
        std::fs::read_to_string(path).unwrap().parse().unwrap()
    }

    #[test]
    fn migrates_profiles_and_folds_role_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let path = old_config(
            tmp.path(),
            &[("A", "a"), ("B", "b")],
            Some("A"),
            "a",
            "[default_profile_per_role]\nHealer = \"B\"\n",
        );
        let original = std::fs::read(&path).unwrap();
        let dir = tmp.path().join("profiles");
        let (config, result) = run(&path, &dir);
        result.unwrap();

        let files = profile_store::load_all(&dir);
        assert_eq!(files.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["A", "B"]);
        assert_eq!(files[1].match_rule.roles, [Role::Healer]);
        assert_eq!(config.profiles.len(), 2);
        let keys = top_keys(&path);
        for gone in ["profiles", "overlay_settings", "default_profile_per_role"] {
            assert!(!keys.contains_key(gone), "{gone} still in config.toml");
        }
        assert_eq!(
            std::fs::read(tmp.path().join("config.toml.pre-profiles.bak")).unwrap(),
            original
        );
    }

    #[test]
    fn live_settings_win_for_active_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let path = old_config(tmp.path(), &[("A", "stored"), ("B", "b")], Some("A"), "live", "");
        let dir = tmp.path().join("profiles");
        let (config, result) = run(&path, &dir);
        result.unwrap();
        let a = profile_store::load_all(&dir)
            .into_iter()
            .find(|p| p.name == "A")
            .unwrap();
        assert_eq!(a.settings.overlay_font_family, "live");
        assert!(a.is_default);
        assert_eq!(config.overlay_settings.overlay_font_family, "live");
    }

    #[test]
    fn no_profiles_makes_default_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let path = old_config(tmp.path(), &[], None, "live", "");
        let dir = tmp.path().join("profiles");
        let (config, result) = run(&path, &dir);
        result.unwrap();
        let files = profile_store::load_all(&dir);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "Default");
        assert!(files[0].is_default);
        assert_eq!(files[0].settings.overlay_font_family, "live");
        assert_eq!(config.active_profile_name.as_deref(), Some("Default"));
    }

    #[test]
    fn empty_dir_and_no_profiles_makes_default_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        std::fs::write(&path, "log_directory = \"/logs\"\n").unwrap();
        let dir = tmp.path().join("profiles");
        std::fs::create_dir(&dir).unwrap();
        let (config, result) = run(&path, &dir);
        result.unwrap();
        assert_eq!(config.profiles.len(), 1);
        assert!(config.profiles[0].is_default);
        assert_eq!(config.active_profile_name.as_deref(), Some("Default"));
        assert_eq!(profile_store::load_all(&dir).len(), 1);
    }

    #[test]
    fn failed_profile_write_leaves_config_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let path = old_config(tmp.path(), &[("A", "a")], Some("A"), "a", "");
        let original = std::fs::read(&path).unwrap();
        let dir = tmp.path().join("profiles");
        std::fs::write(&dir, "not a directory").unwrap();
        let (config, result) = run(&path, &dir);
        assert!(result.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        // Still usable this session, from what config.toml held
        assert_eq!(config.profiles.len(), 1);
        assert!(config.profiles[0].is_default);
        assert_eq!(config.active_profile_name.as_deref(), Some("A"));

        // A save later this session keeps the profiles in config.toml: they live nowhere else yet
        let mut config = config;
        config.overlay_settings.overlay_font_family = "moved".into();
        let _ = config.save_to(&path, &dir);
        let keys = top_keys(&path);
        assert!(keys.contains_key("profiles") && keys.contains_key("overlay_settings"));
        assert!(std::fs::read_to_string(&path).unwrap().contains("moved"));
    }

    #[test]
    fn rerun_on_migrated_config_is_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let path = old_config(tmp.path(), &[("A", "a"), ("B", "b")], Some("B"), "b", "");
        let dir = tmp.path().join("profiles");
        run(&path, &dir).1.unwrap();
        let config_bytes = std::fs::read(&path).unwrap();
        let backup = tmp.path().join("config.toml.pre-profiles.bak");
        let backup_bytes = std::fs::read(&backup).unwrap();
        let (config, result) = run(&path, &dir);
        result.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), config_bytes);
        assert_eq!(std::fs::read(&backup).unwrap(), backup_bytes);
        assert_eq!(config.active_profile_name.as_deref(), Some("B"));
        assert_eq!(config.overlay_settings.overlay_font_family, "b");
    }

    #[test]
    fn colliding_names_get_their_own_files() {
        let tmp = tempfile::tempdir().unwrap();
        let path = old_config(
            tmp.path(),
            &[("PvP/Arena", "a"), ("PvP_Arena", "b")],
            Some("PvP/Arena"),
            "a",
            "",
        );
        let dir = tmp.path().join("profiles");
        let (config, result) = run(&path, &dir);
        result.unwrap();
        let files = profile_store::load_all(&dir);
        assert_eq!(files.len(), 2);
        assert_eq!(files[1].name, "PvP_Arena (2)");
        assert_eq!(files[1].settings.overlay_font_family, "b");
        assert_eq!(config.active_profile_name.as_deref(), Some("PvP/Arena"));
    }

    #[test]
    fn unreadable_default_file_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        std::fs::write(&path, "log_directory = \"/logs\"\n").unwrap();
        let dir = tmp.path().join("profiles");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("Default.toml"), "garbage = [").unwrap();
        let (config, result) = run(&path, &dir);
        result.unwrap();
        assert_eq!(config.profiles.len(), 1);
        assert_eq!(config.profiles[0].name, "Default (2)");
        assert_eq!(std::fs::read(dir.join("Default.toml")).unwrap(), b"garbage = [");
    }
}
