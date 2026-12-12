//! Game environments (Live, PTS, …): list, add, switch. Switching restarts the app.

use baras_core::context::{AppConfigExt, environment};
use baras_core::paths;
use baras_types::GameEnvironments;
use tauri::{AppHandle, State};

use crate::service::ServiceHandle;

#[tauri::command]
pub fn get_game_environments() -> GameEnvironments {
    GameEnvironments {
        active: paths::environment().map(String::from),
        available: paths::list_environments(),
        set_by_flag: environment::is_set_by_flag(),
    }
}

#[tauri::command]
pub fn add_game_environment(name: String) -> Result<(), String> {
    let name = name.trim();
    if !paths::is_valid_environment_name(name) {
        return Err("Use up to 32 letters, digits, - or _ (and not \"Live\")".into());
    }
    if paths::list_environments().iter().any(|n| n.eq_ignore_ascii_case(name)) {
        return Err("That environment already exists".into());
    }
    let dir = paths::environments_dir().ok_or("No config folder")?.join(name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Failed to create {}: {e}", dir.display()))
}

/// Delete a non-Live environment other than this run's; a saved choice of it falls back to Live
#[tauri::command]
pub async fn delete_game_environment(name: String, handle: State<'_, ServiceHandle>) -> Result<(), String> {
    environment::delete(&name)?;
    let mut config = handle.shared.config.write().await;
    if config.game_environment.as_deref() == Some(name.as_str()) {
        config.game_environment = None;
        config.clone().save().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Save the choice and restart into it; None = Live. False when the app can't restart
/// itself: under `tauri dev` the frontend server stops with this process.
#[tauri::command]
pub async fn switch_game_environment(
    name: Option<String>,
    app: AppHandle,
    handle: State<'_, ServiceHandle>,
) -> Result<bool, String> {
    if environment::is_set_by_flag() {
        return Err("This run's environment was set by the --env launch flag".into());
    }
    if let Some(n) = &name
        && !paths::list_environments().contains(n)
    {
        return Err(format!("No environment named {n}"));
    }
    let mut config = handle.shared.config.read().await.clone();
    config.game_environment = name;
    *handle.shared.config.write().await = config.clone();
    config.save().map_err(|e| e.to_string())?;
    if cfg!(debug_assertions) {
        return Ok(false);
    }
    app.restart();
}

/// Open the BARAS config folder (Live's files, `environments/` beside them) in the file browser
#[tauri::command]
pub fn open_config_folder() -> Result<(), String> {
    let dir = paths::config_dir().ok_or("No config folder")?;
    tauri_plugin_opener::open_path(&dir, None::<&str>).map_err(|e| e.to_string())
}
