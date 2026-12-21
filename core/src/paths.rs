//! Where BARAS keeps its own files.

use std::path::PathBuf;
use std::sync::OnceLock;

/// Points every BARAS file (config, history, definitions, caches, logs) at
/// another directory, so a development build leaves the installed one alone.
pub(crate) const CONFIG_DIR_ENV: &str = "BARAS_CONFIG_DIR";

fn override_dir() -> Option<PathBuf> {
    std::env::var_os(CONFIG_DIR_ENV)
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
}

/// Whether `BARAS_CONFIG_DIR` redirects this process away from the default directory
pub fn is_overridden() -> bool {
    override_dir().is_some()
}

/// `~/.config/baras` or the platform equivalent, unless `BARAS_CONFIG_DIR` is set
pub fn config_dir() -> Option<PathBuf> {
    override_dir().or_else(|| dirs::config_dir().map(|p| p.join("baras")))
}

/// `config.toml`. Without the override this is wherever confy has always kept
/// it, which on Windows and macOS is not directly under `config_dir()`.
pub(crate) fn config_file() -> Result<PathBuf, confy::ConfyError> {
    match override_dir() {
        Some(dir) => Ok(dir.join("config.toml")),
        None => confy::get_configuration_file_path("baras", "config"),
    }
}

/// Overlay profiles, one file each, next to `config.toml`
pub fn profiles_dir() -> Result<PathBuf, confy::ConfyError> {
    let file = config_file()?;
    Ok(file
        .parent()
        .map(|p| p.join("profiles"))
        .unwrap_or_else(|| PathBuf::from("profiles")))
}

// ─────────────────────────────────────────────────────────────────────────────
// Game environments
// ─────────────────────────────────────────────────────────────────────────────

/// Carries the game environment to child processes (the parse worker)
pub const ENVIRONMENT_ENV: &str = "BARAS_ENVIRONMENT";

static ENVIRONMENT: OnceLock<Option<String>> = OnceLock::new();

/// Usable as a folder name everywhere, and not the default environment's
pub fn is_valid_environment_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && !name.eq_ignore_ascii_case("live")
}

/// Pick this process's game environment (None = Live). Only the first call counts.
pub fn set_environment(name: Option<String>) {
    let _ = ENVIRONMENT.set(name.filter(|n| is_valid_environment_name(n)));
}

/// The game environment this process works in; None is Live
pub fn environment() -> Option<&'static str> {
    ENVIRONMENT
        .get_or_init(|| {
            std::env::var(ENVIRONMENT_ENV)
                .ok()
                .filter(|n| is_valid_environment_name(n))
        })
        .as_deref()
}

/// One folder per non-Live environment
pub fn environments_dir() -> Option<PathBuf> {
    config_dir().map(|p| p.join("environments"))
}

/// Where per-environment data (history, library, characters, caches, definitions) lives:
/// `config_dir()` on Live, its environment's folder otherwise
pub fn data_dir() -> Option<PathBuf> {
    match environment() {
        Some(name) => environments_dir().map(|p| p.join(name)),
        None => config_dir(),
    }
}

/// The user's effects and encounter/timer edits; each environment has its own
pub fn definitions_dir() -> Option<PathBuf> {
    data_dir().map(|p| p.join("definitions"))
}

/// The user's encounter/timer edits and own encounter files
pub fn user_encounters_dir() -> Option<PathBuf> {
    definitions_dir().map(|p| p.join("encounters"))
}

/// Per-timer enabled/audio/role/cosmetic choices, kept apart from the definitions
pub fn timer_preferences_file() -> Option<PathBuf> {
    data_dir().map(|p| p.join("timer_preferences.toml"))
}

/// The user's own alert sounds, shared by every environment; `.` when there is no config dir
pub fn user_sounds_dir() -> PathBuf {
    config_dir()
        .map(|p| p.join("sounds"))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Non-Live environments, one per folder, sorted
pub fn list_environments() -> Vec<String> {
    let Some(entries) = environments_dir().and_then(|d| std::fs::read_dir(d).ok()) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_valid_environment_name(n))
        .collect();
    names.sort_unstable_by_key(|n| n.to_ascii_lowercase());
    names
}
