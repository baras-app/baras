//! Text and images onto the system clipboard.

use std::sync::Mutex;

use crate::state::MutexExt;

/// Kept for the life of the app: on Linux the contents can vanish with their owner.
static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

pub(super) fn with_clipboard<T>(
    use_it: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, String> {
    let mut slot = CLIPBOARD.locked();
    if slot.is_none() {
        *slot = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
    }
    let result = use_it(slot.as_mut().expect("clipboard was just set"));
    if result.is_err() {
        // A handle that failed may be dead (compositor restart): open a new one next time
        *slot = None;
    }
    result.map_err(|e| e.to_string())
}

/// Puts text on the clipboard (exported definitions)
#[tauri::command]
pub async fn copy_text(text: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || with_clipboard(|c| c.set_text(text)))
        .await
        .map_err(|e| e.to_string())?
}

/// The clipboard's text, for pasting definitions
#[tauri::command]
pub async fn read_clipboard_text() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| with_clipboard(|c| c.get_text()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|_| "The clipboard holds no text".to_string())
}
