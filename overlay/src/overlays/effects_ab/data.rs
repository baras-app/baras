//! What the service sends to the effects overlays

use std::sync::Arc;

use crate::overlays::entity_label;

/// A single effect entry for display
#[derive(Debug, Clone)]
pub struct EffectABEntry {
    /// Effect ID for identification
    pub effect_id: u64,
    /// Ability ID for icon lookup
    pub icon_ability_id: u64,
    /// Display name of the effect
    pub name: String,
    /// Display text override (from definition; falls back to name if empty)
    pub display_text: String,
    /// Remaining time in seconds
    pub remaining_secs: f32,
    /// Total duration in seconds (for progress calculation)
    pub total_secs: f32,
    /// Color (RGBA) - used as fallback if no icon
    pub color: [u8; 4],
    /// Stack count (0 = don't show)
    pub stacks: u8,
    /// Display text already carries the count via `{stack}` — skip the bar-mode "Nx " prefix
    pub stack_in_text: bool,
    /// Source entity name
    pub source_name: String,
    /// Target entity name
    pub target_name: String,
    /// Pre-loaded icon RGBA data (width, height, rgba_bytes) - Arc for cheap cloning
    pub icon: Option<Arc<(u32, u32, Vec<u8>)>>,
    /// Whether to show the icon (true) or use colored square (false)
    pub show_icon: bool,
    /// Whether to display the source entity name
    pub display_source: bool,
    /// Whether to display the target entity name
    pub show_target: bool,
    /// Max total duration budget in seconds (from modifier max_duration_secs).
    pub max_total_secs: Option<f32>,
    /// Remaining seconds until the absolute max cap expires.
    pub max_remaining_secs: Option<f32>,
    /// Uptime placeholder: effect is not currently active — render desaturated,
    /// no countdown or clock wipe.
    pub inactive: bool,
    /// Per-effect stack emphasis (ORed with the overlay's stack_priority config)
    pub stack_priority: bool,
    /// Per-effect countdown visibility (ANDed with the overlay's show_countdown config)
    pub show_countdown: bool,
}

impl EffectABEntry {
    /// Source/target annotation, if any flag is set and the name is known
    pub(super) fn entity_label(&self) -> Option<String> {
        entity_label(
            self.display_source,
            &self.source_name,
            self.show_target,
            &self.target_name,
        )
    }

    pub(super) fn has_entity_label(&self) -> bool {
        (self.display_source && !self.source_name.is_empty()) || (self.show_target && !self.target_name.is_empty())
    }

    /// Progress as 0.0 (expired) to 1.0 (full)
    pub fn progress(&self) -> f32 {
        if self.total_secs <= 0.0 {
            return 1.0;
        }
        (self.remaining_secs / self.total_secs).clamp(0.0, 1.0)
    }

    /// Format remaining time
    pub fn format_time(&self, european: bool) -> String {
        baras_types::formatting::format_countdown_compact(self.remaining_secs, "0", european)
    }

    /// Format max budget text like "12/30" (elapsed / max) if max_total_secs is set
    pub fn format_budget(&self) -> Option<String> {
        let max = self.max_total_secs?;
        let max_remaining = self.max_remaining_secs?;
        let elapsed = (max - max_remaining).max(0.0);
        Some(format!("{:.0}/{:.0}", elapsed, max))
    }
}

/// Data sent from service to effects overlay
#[derive(Debug, Clone, Default)]
pub struct EffectsABData {
    pub effects: Vec<EffectABEntry>,
}
