//! Overlays the user cannot see: less than half of the window lies on any monitor.
//! Checked when overlays are shown, so they can be brought back with one click.

use baras_overlay::platform::{self, MonitorInfo};

use super::{OverlayManager, PositionEvent, SharedOverlayState};
use crate::service::ServiceHandle;

/// Pixels of the window that some monitor shows
fn visible_area(pos: &PositionEvent, monitors: &[MonitorInfo]) -> i64 {
    let (x, y) = (pos.x as i64, pos.y as i64);
    let (right, bottom) = (x + pos.width as i64, y + pos.height as i64);
    monitors
        .iter()
        .map(|m| {
            let w = right.min(m.x as i64 + m.width as i64) - x.max(m.x as i64);
            let h = bottom.min(m.y as i64 + m.height as i64) - y.max(m.y as i64);
            w.max(0) * h.max(0)
        })
        .sum()
}

impl OverlayManager {
    /// Record which running overlays are off screen, from where their windows are.
    /// Called when overlays are shown.
    pub(super) async fn check_offscreen(state: &SharedOverlayState) {
        let overlays: Vec<_> = {
            let s = state.lock().unwrap_or_else(|p| p.into_inner());
            s.all_overlays()
                .into_iter()
                .map(|(kind, tx)| (kind, tx.clone()))
                .collect()
        };
        let monitors = platform::get_all_monitors();
        let mut offscreen = Vec::new();
        for (kind, tx) in overlays {
            if let Some(pos) = Self::query_position(&tx).await
                && visible_area(&pos, &monitors) * 2 < pos.width as i64 * pos.height as i64
            {
                offscreen.push(kind);
            }
        }
        state.lock().unwrap_or_else(|p| p.into_inner()).offscreen = offscreen;
    }

    /// Return every overlay found off screen to its default position
    pub async fn reset_offscreen(state: &SharedOverlayState, service: &ServiceHandle) -> Result<(), String> {
        let kinds = std::mem::take(&mut state.lock().unwrap_or_else(|p| p.into_inner()).offscreen);
        for kind in kinds {
            Self::reset_position(kind.config_key(), state, service).await?;
        }
        service.emit_overlay_status_changed();
        Ok(())
    }
}
