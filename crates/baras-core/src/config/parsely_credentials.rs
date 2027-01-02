//! Parsely.io username and password, kept in `.parsely` next to `config.toml` so the
//! config file can be shared without them. Older versions kept them in `config.toml`.

use super::error::ConfigError;
use crate::user_files;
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

/// Not always beside BARAS's own `config.toml`: on macOS one of the two can be left in the folder they moved from
fn path(config_path: &Path) -> PathBuf {
    let own = crate::paths::config_file().ok().filter(|own| own == config_path);
    own.and_then(|_| crate::paths::config_item(FILE_NAME).ok())
        .unwrap_or_else(|| config_path.with_file_name(FILE_NAME))
}

pub(crate) fn in_config(raw: &toml::Table) -> bool {
    raw.get("parsely")
        .and_then(toml::Value::as_table)
        .is_some_and(|t| KEYS.iter().any(|k| t.contains_key(*k)))
}

/// Unless `config.toml` still holds them: those are newer (only an older version writes them there) and
/// move out on the next config write.
pub fn load(parsely: &mut ParselySettings, raw: &toml::Table, config_path: &Path) {
    if in_config(raw) {
        return;
    }
    // Without the TOML error: it quotes the line, and the reason is logged and shown
    let parse = |bytes: &[u8]| {
        let text = std::str::from_utf8(bytes).ok();
        text.and_then(|t| toml::from_str::<Credentials>(t).ok())
            .ok_or_else(|| "not valid TOML".to_string())
    };
    if let Some(c) = user_files::read(&path(config_path), parse) {
        (parsely.username, parsely.password) = (c.username, c.password);
    }
}

pub(crate) fn strip(table: &mut toml::Table) {
    if let Some(t) = table.get_mut("parsely").and_then(toml::Value::as_table_mut) {
        KEYS.iter().for_each(|k| {
            t.remove(*k);
        });
    }
}

/// Only when its bytes would change; no file for empty credentials.
pub fn write(config_path: &Path, parsely: &ParselySettings) -> Result<(), ConfigError> {
    let file = path(config_path);
    let creds = Credentials {
        username: parsely.username.clone(),
        password: parsely.password.clone(),
    };
    let is_empty = creds.username.is_empty() && creds.password.is_empty();
    // Nothing was entered: every other setting is still saved
    if is_empty && user_files::is_unreadable(&file) {
        return Ok(());
    }
    user_files::may_write(&file).map_err(ConfigError::Write)?;
    let text = toml::to_string(&creds).map_err(|e| ConfigError::Write(std::io::Error::other(e)))?;
    match std::fs::read(&file) {
        Ok(old) if old == text.as_bytes() => return Ok(()),
        Err(_) if is_empty => return Ok(()),
        _ => {}
    }
    baras_engine::atomic_write::write_atomic(&file, text.as_bytes()).map_err(ConfigError::Write)?;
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
    use crate::config::app_config::write_config;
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
    fn an_unreadable_file_is_kept_while_other_settings_are_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let config_path = tmp.path().join("config.toml");
        let broken = "username = \"me\"\npassword = \"sec\"ret\"\n";
        std::fs::write(path(&config_path), broken).unwrap();

        let mut cfg = AppConfig::default();
        load(&mut cfg.parsely, &toml::Table::new(), &config_path);
        write_config(&config_path, &cfg).unwrap();
        assert!(config_path.exists());
        cfg.parsely.username = "other".into();
        assert!(write_config(&config_path, &cfg).is_err());
        assert_eq!(std::fs::read_to_string(path(&config_path)).unwrap(), broken);
    }

    #[test]
    fn empty_credentials_create_no_file() {
        let tmp = tempfile::tempdir().unwrap();
        let config_path = tmp.path().join("config.toml");
        write_config(&config_path, &AppConfig::default()).unwrap();
        assert!(!path(&config_path).exists());
    }
}
