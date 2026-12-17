//! What the service sends to the ability cast overlay

use std::sync::Arc;
use std::time::Instant;

/// A single cast pushed from the service
#[derive(Debug, Clone)]
pub struct AbilityCastEntry {
    pub ability_id: u64,
    pub name: String,
    pub cast_at: Instant,
    /// Pre-loaded icon RGBA data (width, height, rgba_bytes)
    pub icon: Option<Arc<(u32, u32, Vec<u8>)>>,
}

/// Data sent from the service to the ability cast overlay.
/// Non-empty appends new casts; empty clears the list.
#[derive(Debug, Clone, Default)]
pub struct AbilityCastData {
    pub entries: Vec<AbilityCastEntry>,
}
