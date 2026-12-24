use super::Engine;
use crate::combat_log::CombatEvent;
use crate::encounter::ShieldCredit;

/// What is known of the fight around one event
#[derive(Debug, Clone)]
pub struct EventContext<'a> {
    /// None before combat
    pub combat_time_secs: Option<f32>,
    pub phase_id: Option<&'a str>,
    pub phase_name: Option<&'a str>,
    pub area_name: &'a str,
    pub boss_name: Option<&'a str>,
    pub difficulty: Option<&'a str>,
    /// By the definitions of the fight the event belongs to
    pub target_is_boss: bool,
    /// Whose shields took the hit
    pub shield_credits: &'a [ShieldCredit],
}

impl Engine {
    /// Right after the step the event came with: the event and all it set off, timers included, are in it
    pub fn event_context(&self, event: &CombatEvent) -> EventContext<'_> {
        let encounter = self.cache.current_encounter();
        let boss = encounter.active_boss_definition().map(|boss| &boss.def);
        let phase_id = encounter.mechanics.phase();
        let area = &self.cache.current_area;
        EventContext {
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
            shield_credits: self.cache.shields.credits(),
        }
    }
}
