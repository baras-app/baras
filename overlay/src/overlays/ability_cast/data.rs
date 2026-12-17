//! What the service sends to the ability cast overlay

use std::time::Instant;

use crate::icons::IconData;

/// A single cast pushed from the service
#[derive(Debug, Clone)]
pub struct AbilityCastEntry {
    pub ability_id: u64,
    pub name: String,
    pub cast_at: Instant,
    /// Pre-loaded icon RGBA data (width, height, rgba_bytes)
    pub icon: Option<IconData>,
}

/// Data sent from the service to the ability cast overlay.
/// Non-empty appends new casts; empty clears the list.
#[derive(Debug, Clone, Default)]
pub struct AbilityCastData {
    pub entries: Vec<AbilityCastEntry>,
}
