use std::collections::HashMap;

use baras_types::NpcHealth;
use baras_types::formatting;

use crate::icons::IconData;
use crate::utils::share_of;

#[derive(Debug, Clone)]
pub struct BossEffectIcon {
    pub effect_id: u64,
    pub icon_ability_id: u64,
    pub name: String,
    pub remaining_secs: f32,
    pub total_secs: f32,
    pub color: [u8; 4],
    pub show_icon: bool,
    pub icon: Option<IconData>,
}

impl BossEffectIcon {
    pub(crate) fn progress(&self) -> f32 {
        share_of(self.remaining_secs, self.total_secs).unwrap_or(1.0)
    }

    /// Empty without an end
    pub(crate) fn format_time(&self, european: bool) -> String {
        if self.total_secs <= 0.0 {
            return String::new();
        }
        formatting::format_countdown_compact(self.remaining_secs, "0", european)
    }
}

#[derive(Debug, Clone, Default)]
pub struct BossHealthData {
    /// Sorted by encounter order
    pub entries: Vec<NpcHealth>,
    /// Keyed by entity id, not name, so NPCs sharing a display name show only their own effects
    pub boss_icons: HashMap<i64, Vec<BossEffectIcon>>,
    /// Keyed by `ActiveShield::icon_ability_id`
    pub shield_icons: HashMap<u64, IconData>,
    /// Clears even when `clear_after_combat` is off: sent at a new encounter's start so a stale bar
    /// doesn't linger into the next fight
    pub force_clear: bool,
}
