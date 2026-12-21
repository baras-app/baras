use std::time::Instant;

use crate::icons::IconData;

#[derive(Debug, Clone)]
pub struct AbilityCastEntry {
    pub ability_id: u64,
    pub name: String,
    pub cast_at: Instant,
    pub icon: Option<IconData>,
}

/// Non-empty appends new casts; empty clears the list
#[derive(Debug, Clone, Default)]
pub struct AbilityCastData {
    pub entries: Vec<AbilityCastEntry>,
}
