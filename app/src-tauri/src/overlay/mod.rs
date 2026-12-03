//! Overlay management module
//!
//! Handles overlay lifecycle and state management.
//!
//! # Module Structure
//!
//! - `types` - Core type definitions (`MetricType`, `OverlayType`)
//! - `state` - Runtime state management (`OverlayState`, `OverlayCommand`, `OverlayHandle`)
//! - `spawn` - Overlay creation and spawning functions
//! - `manager` - High-level overlay lifecycle operations
//! - `metrics` - Metric entry creation helpers

mod manager;
mod metrics;
mod moved;
mod offscreen;
mod spawn;
mod state;
pub mod steps;
mod types;

use std::sync::{Arc, Mutex};

// ─────────────────────────────────────────────────────────────────────────────
// Shared State Type
// ─────────────────────────────────────────────────────────────────────────────

/// Type alias for shared overlay state (used in Tauri managed state)
pub type SharedOverlayState = Arc<Mutex<state::OverlayState>>;

// ─────────────────────────────────────────────────────────────────────────────
// Re-exports
// ─────────────────────────────────────────────────────────────────────────────

// Types
pub use types::{MetricType, OverlayType};

// State management
pub use state::{OverlayCommand, OverlayHandle, OverlayState, PositionEvent};

// Spawn functions
pub use spawn::{
    create_boss_health_overlay, create_combat_time_overlay, create_metric_overlay, create_operation_timer_overlay,
    create_personal_overlay, create_raid_overlay, set_overlay_fps,
};

// Manager
pub use manager::OverlayManager;

// Metrics helpers
pub use metrics::{create_all_entries, create_entries_for_type, create_incoming_damage_entries};

// ─────────────────────────────────────────────────────────────────────────────
// Appearance Helper
// ─────────────────────────────────────────────────────────────────────────────

use baras_core::context::{OverlayAppearanceConfig, OverlaySettings};

/// Get appearance for a metric overlay type with correct type-specific defaults.
///
/// If the user has saved custom appearance settings, those are returned.
/// Otherwise, returns the default appearance with the correct bar color for this type.
pub fn get_appearance_for_type(settings: &OverlaySettings, overlay_type: MetricType) -> OverlayAppearanceConfig {
    let key = overlay_type.config_key();
    let mut appearance = match settings.appearances.get(key) {
        Some(saved) => saved.clone(),
        // No saved appearance - use type-specific default
        None => overlay_type.default_appearance(),
    };
    // The overlay only ever sees the resolved spacing and radius
    appearance.bar_gap.get_or_insert(settings.metric_bar_gap);
    appearance.bar_radius.get_or_insert(settings.metric_bar_radius);
    appearance
}
