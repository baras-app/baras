//! Copy or save a boss pull's summary card.

use baras_overlay::summary_card::Card;
use serde::{Deserialize, Serialize};
use tauri::State;

use super::clipboard::with_clipboard;
use crate::service::ServiceHandle;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SummaryOutput {
    Image,
    Text,
    File,
}

/// What a copy did, with the card's Parsely link for the "Copy Link" follow-up
#[derive(Serialize)]
pub struct CardCopied {
    /// False when the save dialog was cancelled
    pub done: bool,
    pub link: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SummaryKind {
    Group,
    /// The local player's own numbers
    Personal,
    /// One challenge by its position on the encounter; `occurrence` picks one window
    Challenge {
        index: usize,
        occurrence: Option<usize>,
    },
    /// A training dummy parse; `player` names whose
    Dummy,
}

#[tauri::command]
pub async fn copy_encounter_summary(
    app: tauri::AppHandle,
    handle: State<'_, ServiceHandle>,
    encounter_idx: u32,
    card: SummaryKind,
    output: SummaryOutput,
    percentiles: bool,
    player: Option<String>,
) -> Result<CardCopied, String> {
    let card = match card {
        SummaryKind::Group => Card::Group(handle.summary_card(encounter_idx, percentiles).await?),
        SummaryKind::Personal => {
            let player = handle.local_player_name().await?;
            let card = handle.summary_card(encounter_idx, percentiles).await?;
            if !card.players.iter().any(|p| p.name == player) {
                return Err("You were not in this pull".to_string());
            }
            Card::Personal(card, player)
        }
        SummaryKind::Challenge { index, occurrence } => {
            Card::Challenge(handle.challenge_card(encounter_idx, index, occurrence).await?)
        }
        SummaryKind::Dummy => {
            let player = player.ok_or("No player given")?;
            Card::Dummy(handle.dummy_card(encounter_idx, player, percentiles).await?)
        }
    };
    deliver(app, card, output).await
}

/// Copies one run from Raid Summaries as a card.
#[tauri::command]
pub async fn copy_run_summary(
    app: tauri::AppHandle,
    handle: State<'_, ServiceHandle>,
    filename: String,
    start_ms: i64,
    output: SummaryOutput,
) -> Result<CardCopied, String> {
    let card = Card::Run(handle.run_card(filename, start_ms).await?);
    deliver(app, card, output).await
}

/// Puts the card on the clipboard or in a file the user picks.
async fn deliver(app: tauri::AppHandle, card: Card, output: SummaryOutput) -> Result<CardCopied, String> {
    let link = card.link().map(str::to_string);
    let done = tauri::async_runtime::spawn_blocking(move || match output {
        SummaryOutput::Text => with_clipboard(|c| c.set_text(card.text())).map(|()| true),
        SummaryOutput::Image => {
            let image = card.render();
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
                .title()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-'))
                .collect();
            name.push_str(".png");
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
            let image = card.render();
            let png = baras_overlay::utils::encode_png(image.width, image.height, image.rgba)?;
            std::fs::write(path, png).map_err(|e| e.to_string())?;
            Ok(true)
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(CardCopied { done, link })
}
