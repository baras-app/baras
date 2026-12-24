use crate::combat_log::CombatEvent;
use crate::encounter::ShieldCredit;
use crate::state::SessionCache;

/// What a row says about the fight around its event
pub(super) struct RowContext<'a> {
    pub encounter_idx: u32,
    /// None before combat
    pub combat_time_secs: Option<f32>,
    pub phase_id: Option<&'a str>,
    pub phase_name: Option<&'a str>,
    pub area_name: &'a str,
    pub boss_name: Option<&'a str>,
    pub difficulty: Option<&'a str>,
    /// By the definitions of the fight the event belongs to
    pub target_is_boss: bool,
    pub shield_credits: &'a [ShieldCredit],
}

impl<'a> RowContext<'a> {
    /// Once the event and all it set off, timers included, are in `cache`
    pub fn of(event: &CombatEvent, cache: &'a SessionCache, encounter_idx: u32) -> Self {
        let encounter = cache.current_encounter();
        let boss = encounter.active_boss_definition().map(|boss| &boss.def);
        let phase_id = encounter.mechanics.phase();
        let area = &cache.current_area;
        Self {
            encounter_idx,
            // Capped at the end of the fight, so grace-window rows do not raise MAX(combat_time_secs)
            combat_time_secs: encounter.lifecycle.compute_combat_time_secs(event.timestamp),
            phase_id,
            phase_name: boss
                .zip(phase_id)
                .and_then(|(boss, id)| boss.phases.iter().find(|phase| phase.id == id))
                .map(|phase| phase.name.as_str()),
            area_name: &area.area_name,
            boss_name: boss.map(|boss| boss.name.as_str()),
            difficulty: Some(area.difficulty_name.as_str()).filter(|name| !name.is_empty()),
            target_is_boss: encounter.is_boss_npc(event.target_entity.class_id),
            shield_credits: cache.shields.credits(),
        }
    }
}
