//! Main window commands

use tauri::{WebviewWindow, command};

/// Zoom the main window's page (Settings → UI scale), as the webview's own
/// zoom so charts and pointer hit-testing scale with it
#[command]
pub async fn set_ui_zoom(window: WebviewWindow, scale: f64) -> Result<(), String> {
    window.set_zoom(scale.clamp(0.5, 2.0)).map_err(|e| e.to_string())
}

/// Dev builds started with `--review-tips` (`just dev --review-tips`): the tip
/// card pages through every tip and saves nothing
#[command]
pub fn review_tips() -> bool {
    cfg!(debug_assertions) && std::env::args().any(|a| a == "--review-tips")
}
