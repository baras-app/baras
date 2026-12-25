use crate::game_time::GameTime;

use crate::name::Name;

#[derive(Debug, Clone)]
pub(in crate::effects) struct PendingAoeRefresh {
    pub ability_id: i64,
    pub source_id: i64,
    pub timestamp: GameTime,
    pub primary_target: i64,
}

/// Consumed by the next DamageTaken event from the same ability.
#[derive(Debug, Clone)]
pub(in crate::effects) struct PendingDotRefresh {
    pub ability_id: i64,
    pub source_id: i64,
    pub timestamp: GameTime,
    /// None when unknown or self. Only a hit on this target confirms: a bystander's DOT tick must not claim it.
    pub target_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub(in crate::effects) struct AoeRefreshCollecting {
    pub ability_id: i64,
    /// Its name, for refresh abilities selected by name
    pub ability_name: Name,
    pub source_id: i64,
    pub anchor_timestamp: GameTime,
    /// Within the ±10ms window
    pub targets: Vec<i64>,
}
