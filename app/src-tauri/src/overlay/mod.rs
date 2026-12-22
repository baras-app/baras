mod manager;
mod metrics;
mod moved;
mod offscreen;
mod spawn;
mod state;
pub mod steps;

use std::sync::{Arc, Mutex};

// ─────────────────────────────────────────────────────────────────────────────
// Shared State Type
// ─────────────────────────────────────────────────────────────────────────────

pub type SharedOverlayState = Arc<Mutex<state::OverlayState>>;

// ─────────────────────────────────────────────────────────────────────────────
// Re-exports
// ─────────────────────────────────────────────────────────────────────────────

pub use baras_types::{MetricType, OverlayType};

pub use state::{OverlayCommand, OverlayHandle, OverlayState, PositionEvent, snapshot_slot};

pub use spawn::set_overlay_fps;

pub use manager::OverlayManager;

pub use metrics::combat_payloads;

// ─────────────────────────────────────────────────────────────────────────────
// Appearance Helper
// ─────────────────────────────────────────────────────────────────────────────

use baras_core::context::{OverlayAppearanceConfig, OverlaySettings};

/// The user's saved appearance, else the default with this type's bar color.
pub fn get_appearance_for_type(settings: &OverlaySettings, overlay_type: MetricType) -> OverlayAppearanceConfig {
    resolved_appearance(settings, overlay_type.config_key(), || {
        overlay_type.default_appearance()
    })
}

/// The overlay only ever sees the gap, not whether it follows the global value
pub fn resolved_appearance(
    settings: &OverlaySettings,
    key: &str,
    default: impl FnOnce() -> OverlayAppearanceConfig,
) -> OverlayAppearanceConfig {
    let mut appearance = settings.appearances.get(key).cloned().unwrap_or_else(default);
    appearance.bar_gap.get_or_insert(settings.metric_bar_gap);
    appearance
}
