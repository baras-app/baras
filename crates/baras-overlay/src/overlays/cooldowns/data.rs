use crate::icons::IconData;
use crate::overlays::entity_label;
use crate::utils::share_of;
use crate::widgets::colors;

#[derive(Debug, Clone)]
pub struct CooldownEntry {
    pub ability_id: u64,
    pub name: String,
    pub remaining_secs: f32,
    pub total_secs: f32,
    pub icon_ability_id: u64,
    pub charges: u8,
    /// Above 1 the charges are shown, also at 0
    pub max_charges: u8,
    /// Fallback if no icon
    pub color: [u8; 4],
    pub source_name: String,
    pub target_name: String,
    pub icon: Option<IconData>,
    /// False = colored square
    pub show_icon: bool,
    pub display_source: bool,
    pub show_target: bool,
    /// remaining <= cooldown_ready_secs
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

    pub(super) fn time_color(&self, base: tiny_skia::Color) -> tiny_skia::Color {
        if self.is_in_ready_state {
            colors::cooldown_ready()
        } else {
            base
        }
    }

    pub(super) fn entity_label(&self) -> Option<String> {
        entity_label(
            self.display_source,
            &self.source_name,
            self.show_target,
            &self.target_name,
        )
    }

    /// 0.0 (just started) to 1.0 (ready)
    pub(crate) fn progress(&self) -> f32 {
        share_of(self.total_secs - self.remaining_secs, self.total_secs).unwrap_or(1.0)
    }

    /// Empty without an end
    pub(crate) fn format_time(&self, european: bool) -> String {
        if self.total_secs <= 0.0 && !self.is_in_ready_state {
            return String::new();
        }
        baras_types::formatting::format_countdown(self.remaining_secs, "s", "Ready", european)
    }
}

#[derive(Debug, Clone, Default)]
pub struct CooldownData {
    pub entries: Vec<CooldownEntry>,
}
