//! Only positions the user moved are ever saved: where the app placed an overlay itself (pushed
//! onto the screen, onto another monitor) is never written over the user's saved position.

use super::{OverlayManager, OverlayType, PositionEvent, SharedOverlayState};

/// A display change can move the window and keep its home, or the other way round
fn is_dragged(pos: &PositionEvent, placed: &PositionEvent) -> bool {
    (pos.width, pos.height) != (placed.width, placed.height)
        || ((pos.x, pos.y) != (placed.x, placed.y) && pos.home != placed.home)
}

impl OverlayManager {
    /// Also after the app places them during move mode, so a later save can tell a drag from a placement
    pub(super) async fn record_placement(state: &SharedOverlayState, only: Option<OverlayType>) {
        let overlays: Vec<_> = {
            let s = state.lock().unwrap_or_else(|p| p.into_inner());
            if !s.move_mode {
                return;
            }
            s.all_overlays()
                .into_iter()
                .filter(|(kind, _)| only.is_none_or(|o| o == *kind))
                .map(|(kind, tx)| (kind, tx.clone()))
                .collect()
        };
        for (kind, tx) in overlays {
            if let Some(pos) = Self::query_position(&tx).await {
                let mut s = state.lock().unwrap_or_else(|p| p.into_inner());
                s.placed.insert(kind, pos);
            }
        }
    }

    /// Empty outside move mode: overlays can only be dragged while it is on.
    pub(crate) async fn dragged_positions(state: &SharedOverlayState) -> Vec<PositionEvent> {
        let overlays: Vec<_> = {
            let s = state.lock().unwrap_or_else(|p| p.into_inner());
            s.all_overlays()
                .into_iter()
                .filter_map(|(kind, tx)| s.placed.get(&kind).map(|placed| (placed.clone(), tx.clone())))
                .collect()
        };
        let mut dragged = Vec::new();
        for (placed, tx) in overlays {
            if let Some(pos) = Self::query_position(&tx).await
                && is_dragged(&pos, &placed)
            {
                dragged.push(pos);
            }
        }
        dragged
    }
}
