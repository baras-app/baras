use crate::log::EntityType;

use super::PlayerMetrics;

/// What a player, companion or NPC did in a fight
#[derive(Debug, Clone)]
pub struct EntityMetrics {
    pub entity_type: EntityType,
    /// The part a summary keeps
    pub numbers: PlayerMetrics,
    pub taunt_count: u32,

    // ─── Counts behind the percentages ──────────────────────────────────────
    pub actions: u32,
    pub hits: u32,
    pub crit_hits: u32,
    pub heals: u32,
    pub crit_heals: u32,
    pub total_damage_absorbed: i64,
    /// Hits and those defended
    pub attacks_received: u32,
    pub hits_received: u32,
    /// Dodged, parried, resisted, deflected or missed
    pub attacks_defended: u32,
    pub hits_shielded: u32,
}
