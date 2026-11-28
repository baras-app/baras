use super::settings::OverlaySettings;
use serde::{Deserialize, Serialize};

/// Payload of the `overlay-step` event: a config change made by a move-mode stepper
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OverlayStepPatch {
    Scale { key: String, scale: f32 },
    RaidGrid { columns: u8, rows: u8 },
}

impl OverlayStepPatch {
    pub fn apply(&self, settings: &mut OverlaySettings) {
        match self {
            Self::Scale { key, scale } => settings.set_list_scale(key, *scale),
            Self::RaidGrid { columns, rows } => {
                settings.raid_overlay.grid_columns = *columns;
                settings.raid_overlay.grid_rows = *rows;
            }
        }
    }

    /// Whether both patches set the same value, so the later one replaces the earlier
    pub fn same_target(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Scale { key: a, .. }, Self::Scale { key: b, .. }) => a == b,
            (Self::RaidGrid { .. }, Self::RaidGrid { .. }) => true,
            _ => false,
        }
    }
}
