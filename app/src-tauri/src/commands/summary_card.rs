//! Copy or save a boss pull's summary card.

use std::sync::Mutex;

use baras_overlay::summary_card::{group_text, render_group};
use serde::Deserialize;
use tauri::State;

use crate::service::ServiceHandle;
use crate::state::MutexExt;

/// Kept for the life of the app: on Linux the contents can vanish with their owner.
static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

fn with_clipboard(write: impl FnOnce(&mut arboard::Clipboard) -> Result<(), arboard::Error>) -> Result<(), String> {
    let mut slot = CLIPBOARD.locked();
    if slot.is_none() {
        *slot = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
    }
    let result = write(slot.as_mut().expect("clipboard was just set"));
    if result.is_err() {
        // A handle that failed may be dead (compositor restart): open a new one next time
        *slot = None;
    }
    result.map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SummaryOutput {
    Image,
    Text,
    File,
}

/// `Ok(false)` when the save dialog was cancelled.
#[tauri::command]
pub async fn copy_encounter_summary(
    app: tauri::AppHandle,
    handle: State<'_, ServiceHandle>,
    encounter_idx: u32,
    output: SummaryOutput,
    percentiles: bool,
) -> Result<bool, String> {
    let card = handle.summary_card(encounter_idx, percentiles).await?;
    tauri::async_runtime::spawn_blocking(move || match output {
        SummaryOutput::Text => with_clipboard(|c| c.set_text(group_text(&card))).map(|()| true),
        SummaryOutput::Image => {
            let image = render_group(&card);
            with_clipboard(|c| {
                c.set_image(arboard::ImageData {
                    width: image.width as usize,
                    height: image.height as usize,
                    bytes: image.rgba.into(),
                })
            })
            .map(|()| true)
        }
        SummaryOutput::File => {
            use tauri_plugin_dialog::DialogExt;

            let mut name: String = card
                .boss
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-'))
                .collect();
            let secs = card.duration_secs.max(0);
            name.push_str(&format!(" {}m{:02}s.png", secs / 60, secs % 60));
            let Some(path) = app
                .dialog()
                .file()
                .add_filter("PNG Image", &["png"])
                .set_file_name(name.trim_start())
                .blocking_save_file()
            else {
                return Ok(false);
            };
            let path = path.into_path().map_err(|e| e.to_string())?;
            let image = render_group(&card);
            let png = baras_overlay::utils::encode_png(image.width, image.height, image.rgba)?;
            std::fs::write(path, png).map_err(|e| e.to_string())?;
            Ok(true)
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
