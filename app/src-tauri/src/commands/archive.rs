//! Archive folder: choosing it, moving archives there, and the OneDrive note.

use baras_types::history::ArchiveMoveReport;
use tauri::State;

use crate::service::ServiceHandle;

/// Point the archive at `path` (None = the default folder) and move every
/// archive there. Returns once the move is done.
#[tauri::command]
pub async fn set_archive_directory(
    path: Option<String>,
    handle: State<'_, ServiceHandle>,
) -> Result<ArchiveMoveReport, String> {
    handle.set_archive_directory(path).await
}

/// Move archives a previous move could not, from `from` into the current folder
#[tauri::command]
pub async fn retry_archive_move(from: String, handle: State<'_, ServiceHandle>) -> Result<ArchiveMoveReport, String> {
    handle.retry_archive_move(from).await
}

#[tauri::command]
pub async fn pick_archive_directory(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let folder = app
        .dialog()
        .file()
        .set_title("Select Archive Folder")
        .blocking_pick_folder();

    Ok(folder.map(|f| f.to_string()))
}

/// The current archive folder, resolved (the default when none is set)
#[tauri::command]
pub fn get_archive_directory() -> String {
    baras_core::library::archive_path().to_string_lossy().into_owned()
}

/// Whether `path` is inside a OneDrive-synced folder (always false off Windows)
#[tauri::command]
pub fn is_onedrive_path(path: String) -> bool {
    let roots = baras_core::context::onedrive_roots();
    baras_core::context::is_under_onedrive(std::path::Path::new(&path), &roots)
}
