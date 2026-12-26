use tiny_skia::Color;

use crate::icons::IconData;
use crate::overlays::entity_label;
use crate::utils::share_of;
use crate::widgets::colors;

#[derive(Debug, Clone)]
pub struct EffectEntry {
    pub effect_id: u64,
    pub icon_ability_id: u64,
    pub name: String,
    /// Falls back to name if empty
    pub display_text: String,
    pub remaining_secs: f32,
    pub total_secs: f32,
    /// Fallback if no icon
    pub color: [u8; 4],
    /// 0 = don't show
    pub stacks: u8,
    /// Display text already carries the count via `{stack}` — skip the bar-mode "Nx " prefix
    pub stack_in_text: bool,
    pub source_name: String,
    pub target_name: String,
    pub icon: Option<IconData>,
    /// False = colored square
    pub show_icon: bool,
    pub display_source: bool,
    pub show_target: bool,
    /// Until the furthest end refills can reach (the modifier's max_duration_secs)
    pub max_remaining_secs: Option<f32>,
    /// Uptime placeholder: not active, drawn desaturated without countdown or wipe
    pub inactive: bool,
    /// Per-effect stack emphasis (ORed with the overlay's stack_priority config)
    pub stack_priority: bool,
    /// Per-effect countdown visibility (ANDed with the overlay's show_countdown config)
    pub show_countdown: bool,
}

impl EffectEntry {
    pub(super) fn entity_label(&self) -> Option<String> {
        entity_label(
            self.display_source,
            &self.source_name,
            self.show_target,
            &self.target_name,
        )
    }

    /// Under an icon there is no room for the "T:" of a lone target
    pub(super) fn short_entity_label(&self) -> Option<String> {
        if self.show_target && !(self.display_source && !self.source_name.is_empty()) {
            return Some(self.target_name.clone()).filter(|name| !name.is_empty());
        }
        self.entity_label()
    }

    pub(super) fn has_entity_label(&self) -> bool {
        (self.display_source && !self.source_name.is_empty()) || (self.show_target && !self.target_name.is_empty())
    }

    pub(crate) fn progress(&self) -> f32 {
        share_of(self.remaining_secs, self.total_secs).unwrap_or(1.0)
    }

    pub(crate) fn format_time(&self, european: bool) -> String {
        baras_types::formatting::format_countdown_compact(self.remaining_secs, "0", european)
    }

    /// Whole seconds until the max, rounded up so it never reads less than the countdown, and their color
    pub(super) fn max_text(&self) -> Option<(String, Color)> {
        const TOLERANCE_SECS: f32 = 0.05;
        let max_remaining = self.max_remaining_secs?.max(0.0);
        let is_at_max = max_remaining <= self.remaining_secs + TOLERANCE_SECS;
        Some((format!("{:.0}", max_remaining.ceil()), colors::max_time(is_at_max)))
    }
}

#[derive(Debug, Clone, Default)]
pub struct EffectsData {
    pub effects: Vec<EffectEntry>,
}
