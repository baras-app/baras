//! What the service sends to the boss health overlay

use std::collections::HashMap;
use std::sync::Arc;

use baras_core::OverlayHealthEntry;
use baras_types::formatting;

/// A single effect icon to render beneath a boss HP bar.
#[derive(Debug, Clone)]
pub struct BossEffectIcon {
    pub effect_id: u64,
    pub icon_ability_id: u64,
    pub name: String,
    pub remaining_secs: f32,
    pub total_secs: f32,
    pub color: [u8; 4],
    pub show_icon: bool,
    pub icon: Option<Arc<(u32, u32, Vec<u8>)>>,
}

impl BossEffectIcon {
    pub fn progress(&self) -> f32 {
        if self.total_secs > 0.0 {
            (self.remaining_secs / self.total_secs).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    pub fn format_time(&self, european: bool) -> String {
        formatting::format_countdown_compact(self.remaining_secs, "0", european)
    }
}

/// Data sent from service to boss health overlay
#[derive(Debug, Clone, Default)]
pub struct BossHealthData {
    /// Current boss health entries (sorted by encounter order)
    pub entries: Vec<OverlayHealthEntry>,
    /// Effect icons keyed by NPC entity id (matches OverlayHealthEntry::entity_id).
    /// Keyed by id rather than name so two NPCs that share a display name show
    /// only the effects actually applied to each one.
    pub boss_icons: HashMap<i64, Vec<BossEffectIcon>>,
    /// Decoded game icons for active shields, keyed by `ActiveShield::icon_ability_id`.
    pub shield_icons: HashMap<u64, Arc<(u32, u32, Vec<u8>)>>,
    /// Force the bar to clear even when `clear_after_combat` is disabled. Sent at
    /// the start of a new encounter so a stale boss HP bar doesn't linger into the
    /// next fight (e.g. pulling trash after a boss).
    pub force_clear: bool,
}
