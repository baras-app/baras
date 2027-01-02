//! Game environments (Live, PTS, …). A non-Live environment keeps its log-derived data
//! in its own folder (`paths::data_dir`) and its log directory in `environment.toml`
//! there; `config.toml` keeps Live's log directory. Every other setting is shared.

use crate::config::ConfigError;
use crate::user_files;
use baras_engine::shown;
use baras_types::AppConfig;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const FILE_NAME: &str = "environment.toml";
const LOG_DIRECTORY: &str = "log_directory";

static FROM_FLAG: AtomicBool = AtomicBool::new(false);

#[derive(Default, Serialize, Deserialize)]
struct EnvironmentFile {
    #[serde(default)]
    log_directory: String,
}

/// `environment.toml` of the active environment; None on Live
fn file() -> Option<PathBuf> {
    crate::paths::environment()?;
    crate::paths::data_dir().map(|d| d.join(FILE_NAME))
}

/// Before anything touches BARAS files, the log too: `--env <name>`, else the one saved in `config.toml`. The error is
/// of creating its folder
pub fn init(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let mut args = args.into_iter();
    let mut flag = None;
    while let Some(arg) = args.next() {
        if let Some(name) = arg.strip_prefix("--env=") {
            flag = Some(name.to_string());
        } else if arg == "--env" {
            flag = args.next();
        }
    }
    FROM_FLAG.store(flag.is_some(), Ordering::Relaxed);
    let name = flag.or_else(saved_environment);
    crate::paths::set_environment(name);
    match crate::paths::environment().and_then(|_| crate::paths::data_dir()) {
        Some(dir) => std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", shown(&dir))),
        None => Ok(()),
    }
}

/// The environment came from `--env`, so switching in Settings can't take effect
pub fn is_set_by_flag() -> bool {
    FROM_FLAG.load(Ordering::Relaxed)
}

fn saved_environment() -> Option<String> {
    let text = std::fs::read_to_string(crate::paths::config_file().ok()?).ok()?;
    let table: toml::Table = text.parse().ok()?;
    table.get("game_environment")?.as_str().map(String::from)
}

/// History, library, characters, caches and archived logs; the game's log folder stays. Never the active one.
pub fn delete(name: &str) -> Result<(), String> {
    let root = crate::paths::environments_dir().ok_or("No config folder")?;
    delete_in(&root, name, crate::paths::environment())
}

fn delete_in(root: &Path, name: &str, active: Option<&str>) -> Result<(), String> {
    if !crate::paths::is_valid_environment_name(name) {
        return Err(format!("No environment named {name}"));
    }
    if active == Some(name) {
        return Err("Switch to another environment before deleting this one".into());
    }
    let dir = root.join(name);
    if !dir.is_dir() {
        return Err(format!("No environment named {name}"));
    }
    std::fs::remove_dir_all(&dir).map_err(|e| format!("Failed to delete {}: {e}", shown(&dir)))
}

/// On a non-Live environment, use its own log directory (empty until the user picks one)
pub fn load(cfg: &mut AppConfig) {
    let Some(path) = file() else { return };
    let env: EnvironmentFile = user_files::read_toml(&path).unwrap_or_default();
    cfg.log_directory = env.log_directory;
}

/// Saves the log directory to `environment.toml`, keeping Live's in the `config.toml` table about to be written
pub fn write(table: &mut toml::Table, cfg: &AppConfig, config_path: &Path) -> Result<(), ConfigError> {
    match file() {
        Some(path) => write_to(&path, table, cfg, config_path),
        None => Ok(()),
    }
}

fn write_to(path: &Path, table: &mut toml::Table, cfg: &AppConfig, config_path: &Path) -> Result<(), ConfigError> {
    let env = EnvironmentFile {
        log_directory: cfg.log_directory.clone(),
    };
    let to_io = |e: toml::ser::Error| ConfigError::Write(std::io::Error::other(e));
    let text = toml::to_string_pretty(&env).map_err(to_io)?;
    // Nothing was picked: every other setting is still saved
    let keep = env.log_directory.is_empty() && user_files::is_unreadable(path);
    if !keep && std::fs::read(path).ok().as_deref() != Some(text.as_bytes()) {
        user_files::may_write(path).map_err(ConfigError::Write)?;
        baras_engine::atomic_write::write_atomic(path, text.as_bytes()).map_err(ConfigError::Write)?;
    }
    let live = std::fs::read_to_string(config_path)
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|mut t| t.remove(LOG_DIRECTORY));
    match live {
        Some(dir) => table.insert(LOG_DIRECTORY.into(), dir),
        None => table.remove(LOG_DIRECTORY),
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_log_directory_never_replaces_live() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("config.toml");
        let env_path = dir.path().join(FILE_NAME);
        std::fs::write(&config_path, "log_directory = \"/live\"\n").unwrap();

        let cfg = AppConfig::with_log_directory("/pts".into());
        let mut table = toml::Table::try_from(&cfg).unwrap();
        write_to(&env_path, &mut table, &cfg, &config_path).unwrap();

        assert_eq!(table[LOG_DIRECTORY].as_str(), Some("/live"));
        let env: EnvironmentFile = toml::from_str(&std::fs::read_to_string(&env_path).unwrap()).unwrap();
        assert_eq!(env.log_directory, "/pts");
    }

    #[test]
    fn delete_removes_only_that_environment() {
        let root = tempfile::tempdir().unwrap();
        let (pts, other) = (root.path().join("PTS"), root.path().join("Other"));
        std::fs::create_dir_all(pts.join("history")).unwrap();
        std::fs::create_dir_all(&other).unwrap();

        delete_in(root.path(), "PTS", Some("Other")).unwrap();
        assert!(!pts.exists());
        assert!(other.is_dir());
    }

    #[test]
    fn delete_refuses_active_missing_and_escaping_names() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("PTS")).unwrap();
        assert!(delete_in(root.path(), "PTS", Some("PTS")).is_err());
        assert!(delete_in(root.path(), "Nope", None).is_err());
        assert!(delete_in(root.path(), "..", None).is_err());
        std::fs::create_dir_all(root.path().join("Live")).unwrap();
        assert!(delete_in(root.path(), "Live", None).is_err());
        assert!(delete_in(root.path(), "live", None).is_err());
        assert!(root.path().join("Live").is_dir());
        assert!(delete_in(root.path(), "", None).is_err());
        assert!(root.path().join("PTS").is_dir());
    }

    #[test]
    fn no_live_config_yet_writes_no_log_directory() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = AppConfig::with_log_directory("/pts".into());
        let mut table = toml::Table::try_from(&cfg).unwrap();
        write_to(
            &dir.path().join(FILE_NAME),
            &mut table,
            &cfg,
            &dir.path().join("config.toml"),
        )
        .unwrap();
        assert!(!table.contains_key(LOG_DIRECTORY));
    }
}
