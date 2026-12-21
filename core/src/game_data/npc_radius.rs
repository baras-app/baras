//! NPC hit radii, generated from assets/game-data/npc_radius.csv. The game measures range to
//! the edge of this circle around an NPC, not to the centre the log reports.

include!(concat!(env!("OUT_DIR"), "/npc_radius.rs"));

/// Metres from an NPC's centre to the edge ranges are measured from.
pub(crate) fn npc_radius(npc_id: i64) -> f32 {
    NPC_RADII.get(&npc_id).copied().unwrap_or(1.0)
}
