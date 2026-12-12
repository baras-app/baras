//! Game environments (Live, PTS, …). A non-Live environment keeps its log-derived data
//! in its own folder (`paths::data_dir`) and its log directory in `environment.toml`
//! there; `config.toml` keeps Live's log directory. Every other setting is shared.

use super::error::ConfigError;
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

/// Pick the environment before anything touches BARAS files: `--env <name>` from the
/// command line, else the one saved in `config.toml`. Creates its folder.
pub fn init(args: impl IntoIterator<Item = String>) {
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
    if crate::paths::environment().is_some()
        && let Some(dir) = crate::paths::data_dir()
        && let Err(e) = std::fs::create_dir_all(&dir)
    {
        eprintln!("Failed to create environment folder {}: {e}", dir.display());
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

/// On a non-Live environment, use its own log directory (empty until the user picks one)
pub fn load(cfg: &mut AppConfig) {
    let Some(path) = file() else { return };
    let env: EnvironmentFile = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_default();
    cfg.log_directory = env.log_directory;
}

/// On a non-Live environment, save the log directory to `environment.toml` and keep
/// Live's in the `config.toml` table about to be written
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
    if std::fs::read(path).ok().as_deref() != Some(text.as_bytes()) {
        crate::atomic_write::write_atomic(path, text.as_bytes()).map_err(ConfigError::Write)?;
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
