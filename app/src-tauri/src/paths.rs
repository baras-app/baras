//! App resource paths that need the Tauri `AppHandle`; pure paths live in `baras_core::paths`

use std::path::PathBuf;

use tauri::{AppHandle, Manager};

/// The encounter definitions shipped in the app's resources
pub(crate) fn bundled_encounters_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .resolve("definitions/encounters", tauri::path::BaseDirectory::Resource)
        .ok()
}
