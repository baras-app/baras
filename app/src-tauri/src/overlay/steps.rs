//! Move-mode stepper clicks: forwarded from overlay threads to one handler that edits the saved config

use std::sync::OnceLock;

use baras_overlay::{StepRequest, StepperId};
use baras_types::{MAX_LIST_SCALE, MIN_LIST_SCALE, OverlayStepPatch};
use tauri::Emitter;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use super::{OverlayCommand, OverlayManager, OverlayType, SharedOverlayState};
use crate::service::ServiceHandle;
use crate::state::MutexExt;

const SCALE_STEP: f32 = 0.05;
const GRID_COLUMNS: std::ops::RangeInclusive<u8> = 1..=6;
const GRID_ROWS: std::ops::RangeInclusive<u8> = 1..=24;

static STEP_TX: OnceLock<UnboundedSender<(OverlayType, StepRequest)>> = OnceLock::new();

pub fn send(kind: OverlayType, step: StepRequest) {
    if let Some(tx) = STEP_TX.get() {
        let _ = tx.send((kind, step));
    }
}

pub fn spawn_handler(overlay_state: SharedOverlayState, service: ServiceHandle) {
    let (tx, mut rx) = unbounded_channel();
    if STEP_TX.set(tx).is_err() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        while let Some((kind, step)) = rx.recv().await {
            match step.id {
                StepperId::Scale => step_scale(kind, step.delta, &overlay_state, &service).await,
                StepperId::RaidRows | StepperId::RaidColumns => step_raid_grid(step, &overlay_state, &service).await,
            }
        }
    });
}

async fn step_scale(kind: OverlayType, delta: i8, overlay_state: &SharedOverlayState, service: &ServiceHandle) {
    let key = kind.config_key();
    let mut config = service.config().await;

    let current = {
        let state = overlay_state.locked();
        state.preview.as_ref().and_then(|p| p.list_scale(key))
    }
    .or_else(|| config.overlay_settings.list_scale(key));
    let Some(current) = current else { return };

    let next =
        (((current + f32::from(delta) * SCALE_STEP) * 20.0).round() / 20.0).clamp(MIN_LIST_SCALE, MAX_LIST_SCALE);
    if (next - current).abs() < f32::EPSILON {
        return;
    }

    let patch = OverlayStepPatch::Scale {
        key: key.to_string(),
        scale: next,
    };
    patch.apply(&mut config.overlay_settings);
    if service.update_config(config).await.is_err() {
        return;
    }

    let tx = {
        let mut state = overlay_state.locked();
        if let Some(preview) = state.preview.as_mut() {
            patch.apply(preview);
        }
        state.get_tx(kind).cloned()
    };
    if let Some(tx) = tx {
        let _ = tx.send(OverlayCommand::SetScale(Some(next))).await;
    }
    let _ = service.app_handle.emit("overlay-step", patch);
}

async fn step_raid_grid(step: StepRequest, overlay_state: &SharedOverlayState, service: &ServiceHandle) {
    let mut config = service.config().await;

    let (mut columns, mut rows) = {
        let state = overlay_state.locked();
        let raid = state
            .preview
            .as_ref()
            .map_or(&config.overlay_settings.raid_overlay, |p| &p.raid_overlay);
        (raid.grid_columns, raid.grid_rows)
    };
    let (value, range) = if step.id == StepperId::RaidRows {
        (&mut rows, GRID_ROWS)
    } else {
        (&mut columns, GRID_COLUMNS)
    };
    let next = value
        .saturating_add_signed(step.delta)
        .clamp(*range.start(), *range.end());
    if next == *value {
        return;
    }
    *value = next;

    let patch = OverlayStepPatch::RaidGrid { columns, rows };
    patch.apply(&mut config.overlay_settings);
    let eu = config.european_number_format;
    let saved_update = OverlayManager::create_config_update(OverlayType::Raid, &config.overlay_settings, eu);
    if service.update_config(config).await.is_err() {
        return;
    }

    // The overlay shows the preview when one is active, so its other unsaved raid edits stay
    let (tx, update) = {
        let mut state = overlay_state.locked();
        let update = match state.preview.as_mut() {
            Some(preview) => {
                patch.apply(preview);
                OverlayManager::create_config_update(OverlayType::Raid, preview, eu)
            }
            None => saved_update,
        };
        (state.get_tx(OverlayType::Raid).cloned(), update)
    };
    if let Some(tx) = tx {
        let _ = tx.send(OverlayCommand::UpdateConfig(update)).await;
        // Re-grown or re-placed slots start empty
        service.refresh_raid_frames().await;
        OverlayManager::save_positions_delayed(vec![(OverlayType::Raid.config_key().to_string(), tx)], service).await;
    }
    let _ = service.app_handle.emit("overlay-step", patch);
}
