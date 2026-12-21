//! Parsely.io username and password, kept in `.parsely` next to `config.toml` so the
//! config file can be shared without them. Older versions kept them in `config.toml`.

use super::error::ConfigError;
use baras_types::ParselySettings;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FILE_NAME: &str = ".parsely";
const KEYS: [&str; 2] = ["username", "password"];

#[derive(Default, Serialize, Deserialize)]
struct Credentials {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
}

fn path(config_path: &Path) -> PathBuf {
    config_path.with_file_name(FILE_NAME)
}

/// Whether `config.toml` as written still holds the credentials
pub(crate) fn in_config(raw: &toml::Table) -> bool {
    raw.get("parsely")
        .and_then(toml::Value::as_table)
        .is_some_and(|t| KEYS.iter().any(|k| t.contains_key(*k)))
}

/// Fill the credentials from `.parsely`, unless `config.toml` still holds them: those are
/// newer (only an older version writes them there) and move out on the next config write.
pub fn load(parsely: &mut ParselySettings, raw: &toml::Table, config_path: &Path) {
    if in_config(raw) {
        return;
    }
    let file = path(config_path);
    let Ok(text) = std::fs::read_to_string(&file) else {
        return;
    };
    match toml::from_str::<Credentials>(&text) {
        Ok(c) => (parsely.username, parsely.password) = (c.username, c.password),
        Err(e) => tracing::error!("Failed to read Parsely credentials from {}: {e}", file.display()),
    }
}

/// Drop the credentials from the `config.toml` table
pub(crate) fn strip(table: &mut toml::Table) {
    if let Some(t) = table.get_mut("parsely").and_then(toml::Value::as_table_mut) {
        KEYS.iter().for_each(|k| {
            t.remove(*k);
        });
    }
}

/// Write `.parsely` when its bytes would change. No file is created for empty credentials.
pub fn write(config_path: &Path, parsely: &ParselySettings) -> Result<(), ConfigError> {
    let file = path(config_path);
    let creds = Credentials {
        username: parsely.username.clone(),
        password: parsely.password.clone(),
    };
    let text = toml::to_string(&creds).map_err(|e| ConfigError::Write(std::io::Error::other(e)))?;
    match std::fs::read(&file) {
        Ok(old) if old == text.as_bytes() => return Ok(()),
        Err(_) if creds.username.is_empty() && creds.password.is_empty() => return Ok(()),
        _ => {}
    }
    crate::atomic_write::write_atomic(&file, text.as_bytes()).map_err(ConfigError::Write)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::config::write_config;
    use baras_types::AppConfig;

    fn raw(path: &Path) -> toml::Table {
        std::fs::read_to_string(path).unwrap().parse().unwrap()
    }

    #[test]
    fn credentials_move_out_of_config_and_load_back() {
        let tmp = tempfile::tempdir().unwrap();
        let config_path = tmp.path().join("config.toml");
        std::fs::write(
            &config_path,
            "[parsely]\nusername = \"me\"\npassword = \"secret\"\nguilds = [\"G\"]\n",
        )
        .unwrap();

        // Old file: credentials come from config.toml, then move on the first write
        let mut cfg: AppConfig = confy::load_path(&config_path).unwrap();
        load(&mut cfg.parsely, &raw(&config_path), &config_path);
        assert_eq!(cfg.parsely.password, "secret");
        write_config(&config_path, &cfg).unwrap();

        let after = raw(&config_path);
        assert!(!in_config(&after));
        assert!(after["parsely"]["guilds"].as_array().is_some());

        // Next start: config.toml has none, `.parsely` fills them in
        let mut cfg: AppConfig = confy::load_path(&config_path).unwrap();
        assert!(cfg.parsely.password.is_empty());
        load(&mut cfg.parsely, &after, &config_path);
        assert_eq!(
            (cfg.parsely.username.as_str(), cfg.parsely.password.as_str()),
            ("me", "secret")
        );
    }

    #[test]
    fn empty_credentials_create_no_file() {
        let tmp = tempfile::tempdir().unwrap();
        let config_path = tmp.path().join("config.toml");
        write_config(&config_path, &AppConfig::default()).unwrap();
        assert!(!path(&config_path).exists());
    }
}
