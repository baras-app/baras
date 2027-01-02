use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Points every BARAS file (config, history, definitions, caches, logs) at
/// another directory, so a development build leaves the installed one alone.
pub(crate) const CONFIG_DIR_ENV: &str = "BARAS_CONFIG_DIR";

/// A file or folder of ours that is there and cannot be read. One that is not there yet is nothing to say
pub(crate) fn warn_unless_missing(path: &Path, error: &std::io::Error) {
    if error.kind() != std::io::ErrorKind::NotFound {
        tracing::warn!(path = %baras_engine::shown(path), %error, "Could not read it, going on without");
    }
}

fn override_dir() -> Option<PathBuf> {
    std::env::var_os(CONFIG_DIR_ENV)
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
}

pub fn is_overridden() -> bool {
    override_dir().is_some()
}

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

pub const ENVIRONMENT_ENV: &str = "BARAS_ENVIRONMENT";

static ENVIRONMENT: OnceLock<Option<String>> = OnceLock::new();

pub fn is_valid_environment_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && !name.eq_ignore_ascii_case("live")
}

pub fn set_environment(name: Option<String>) {
    let _ = ENVIRONMENT.set(name.filter(|n| is_valid_environment_name(n)));
}

pub fn environment() -> Option<&'static str> {
    ENVIRONMENT
        .get_or_init(|| {
            std::env::var(ENVIRONMENT_ENV)
                .ok()
                .filter(|n| is_valid_environment_name(n))
        })
        .as_deref()
}

pub fn environments_dir() -> Option<PathBuf> {
    config_dir().map(|p| p.join("environments"))
}

pub fn data_dir() -> Option<PathBuf> {
    match environment() {
        Some(name) => environments_dir().map(|p| p.join(name)),
        None => config_dir(),
    }
}

pub fn definitions_dir() -> Option<PathBuf> {
    data_dir().map(|p| p.join("definitions"))
}

pub fn user_encounters_dir() -> Option<PathBuf> {
    definitions_dir().map(|p| p.join("encounters"))
}

pub fn user_effects_file() -> Option<PathBuf> {
    definitions_dir().map(|p| p.join("effects.toml"))
}

pub fn talent_picks_file() -> Option<PathBuf> {
    definitions_dir().map(|p| p.join("talents.toml"))
}

pub fn timer_preferences_file() -> Option<PathBuf> {
    data_dir().map(|p| p.join("timer_preferences.toml"))
}

pub fn user_sounds_dir() -> PathBuf {
    config_dir()
        .map(|p| p.join("sounds"))
        .unwrap_or_else(|| PathBuf::from("."))
}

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
