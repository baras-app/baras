//! Paths only the app knows; those of its files other programs read too are in `baras_core::paths`

use std::path::PathBuf;

use tauri::{AppHandle, Manager};

/// Linux: the permission to read the screen, kept between runs
pub(crate) fn screen_capture_token() -> Option<PathBuf> {
    baras_core::paths::config_dir().map(|dir| dir.join("screen-capture-token"))
}

/// The effect definitions shipped in the app's resources
pub(crate) fn bundled_effects_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .resolve("definitions/effects", tauri::path::BaseDirectory::Resource)
        .ok()
        .filter(|dir| dir.exists())
}

/// The talent trees shipped in the app's resources
pub(crate) fn bundled_talents_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .resolve("definitions/talents", tauri::path::BaseDirectory::Resource)
        .ok()
        .filter(|dir| dir.exists())
}

/// The encounter definitions shipped in the app's resources
pub(crate) fn bundled_encounters_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .resolve("definitions/encounters", tauri::path::BaseDirectory::Resource)
        .ok()
}

/// `icons.csv` and `icons.zip` from the app's resources, in development from the repo
pub(crate) fn icons_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .resolve("icons", tauri::path::BaseDirectory::Resource)
        .ok()
        .filter(|dir| dir.exists())
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons")))
}
