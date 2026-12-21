use chrono::NaiveDateTime;

use crate::context::IStr;

#[derive(Debug, Clone)]
pub(super) struct PendingAoeRefresh {
    pub ability_id: i64,
    pub source_id: i64,
    pub timestamp: NaiveDateTime,
    pub primary_target: i64,
}

/// Consumed by the next DamageTaken event from the same ability.
#[derive(Debug, Clone)]
pub(super) struct PendingDotRefresh {
    pub ability_id: i64,
    pub source_id: i64,
    pub timestamp: NaiveDateTime,
    /// None when unknown or self. Only a hit on this target confirms: a bystander's DOT tick must not claim it.
    pub target_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub(super) struct AoeRefreshCollecting {
    pub ability_id: i64,
    /// Its name, for refresh abilities selected by name
    pub ability_name: IStr,
    pub source_id: i64,
    pub anchor_timestamp: NaiveDateTime,
    /// Within the ±10ms window
    pub targets: Vec<i64>,
}
