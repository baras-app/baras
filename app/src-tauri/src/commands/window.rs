//! Main window commands

use tauri::{WebviewWindow, command};

/// Zoom the main window's page (Settings → UI scale), as the webview's own
/// zoom so charts and pointer hit-testing scale with it
#[command]
pub async fn set_ui_zoom(window: WebviewWindow, scale: f64) -> Result<(), String> {
    window.set_zoom(scale.clamp(0.5, 2.0)).map_err(|e| e.to_string())
}
