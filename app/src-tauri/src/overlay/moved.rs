//! Which overlays the user moved. Only those positions are ever saved: where the app
//! placed an overlay itself (pushed onto the screen, onto another monitor) is never
//! written over the user's saved position.

use super::{OverlayManager, OverlayType, PositionEvent, SharedOverlayState};

fn geometry(pos: &PositionEvent) -> (i32, i32, u32, u32) {
    (pos.x, pos.y, pos.width, pos.height)
}

impl OverlayManager {
    /// Record where the running overlays are as move mode starts (or after the app
    /// places them during it), so a later save can tell a drag from a placement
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
                s.placed.insert(kind, geometry(&pos));
            }
        }
    }

    /// Positions of the overlays moved or resized since move mode started. Empty
    /// outside move mode: overlays can only be dragged while it is on.
    pub(super) async fn dragged_positions(state: &SharedOverlayState) -> Vec<PositionEvent> {
        let overlays: Vec<_> = {
            let s = state.lock().unwrap_or_else(|p| p.into_inner());
            s.all_overlays()
                .into_iter()
                .filter_map(|(kind, tx)| s.placed.get(&kind).map(|placed| (*placed, tx.clone())))
                .collect()
        };
        let mut dragged = Vec::new();
        for (placed, tx) in overlays {
            if let Some(pos) = Self::query_position(&tx).await
                && geometry(&pos) != placed
            {
                dragged.push(pos);
            }
        }
        dragged
    }
}
