use serde::{Deserialize, Serialize};

use crate::DisplayTarget;

/// What changes on many effects at once; `None` leaves a field alone
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectBulkEdit {
    pub enabled: Option<bool>,
    pub audio: Option<bool>,
    pub display_targets: Option<Vec<DisplayTarget>>,
}
