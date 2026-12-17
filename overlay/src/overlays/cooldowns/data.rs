//! What the service sends to the cooldown overlay

use std::sync::Arc;

use crate::overlays::entity_label;
use crate::widgets::colors;

/// A single cooldown entry for display
#[derive(Debug, Clone)]
pub struct CooldownEntry {
    /// Ability ID for identification
    pub ability_id: u64,
    /// Display name of the ability
    pub name: String,
    /// Remaining cooldown in seconds
    pub remaining_secs: f32,
    /// Total cooldown duration in seconds
    pub total_secs: f32,
    /// Ability ID for icon lookup
    pub icon_ability_id: u64,
    /// Charge count (0 = don't show, 1 = single charge, 2+ = show count)
    pub charges: u8,
    /// Max charges (for display purposes)
    pub max_charges: u8,
    /// Color (RGBA) - used as fallback if no icon
    pub color: [u8; 4],
    /// Source entity name (who cast)
    pub source_name: String,
    /// Target entity name (target of ability)
    pub target_name: String,
    /// Pre-loaded icon RGBA data (width, height, rgba_bytes) - Arc for cheap cloning
    pub icon: Option<Arc<(u32, u32, Vec<u8>)>>,
    /// Whether to show the icon (true) or use colored square (false)
    pub show_icon: bool,
    /// Whether to display the source entity name
    pub display_source: bool,
    /// Whether to display the target entity name
    pub show_target: bool,
    /// Whether cooldown is in "ready" state (remaining <= cooldown_ready_secs)
    pub is_in_ready_state: bool,
}

impl CooldownEntry {
    /// Identifies this one entry: the same ability can be tracked for several
    /// sources or targets, so its ID alone would mix their ready pulses up
    pub(super) fn key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.ability_id, &self.source_name, &self.target_name).hash(&mut h);
        h.finish()
    }

    /// Countdown text color: light blue in the ready window, otherwise `base`
    pub(super) fn time_color(&self, base: tiny_skia::Color) -> tiny_skia::Color {
        if self.is_in_ready_state {
            colors::cooldown_ready()
        } else {
            base
        }
    }

    /// Source/target annotation, if any flag is set and the name is known
    pub(super) fn entity_label(&self) -> Option<String> {
        entity_label(
            self.display_source,
            &self.source_name,
            self.show_target,
            &self.target_name,
        )
    }

    /// Progress as 0.0 (just started) to 1.0 (ready)
    pub fn progress(&self) -> f32 {
        if self.total_secs <= 0.0 {
            return 1.0;
        }
        let elapsed = self.total_secs - self.remaining_secs;
        (elapsed / self.total_secs).clamp(0.0, 1.0)
    }

    /// Format remaining time
    pub fn format_time(&self, european: bool) -> String {
        baras_types::formatting::format_countdown(self.remaining_secs, "s", "Ready", european)
    }

    /// Is the cooldown ready (off cooldown)?
    pub fn is_ready(&self) -> bool {
        self.remaining_secs <= 0.0
    }
}

/// Data sent from service to cooldown overlay
#[derive(Debug, Clone, Default)]
pub struct CooldownData {
    pub entries: Vec<CooldownEntry>,
}
