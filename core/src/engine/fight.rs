use crate::combat_log::EntityType;
use crate::context::GameTime;
use crate::dsl::BossEncounterDefinition;
use crate::encounter::metrics::{PlayerMetrics, calculate_entity_metrics};
use crate::encounter::{CombatEncounter, OverlayHealthEntry};
use crate::state::SessionCache;

/// The fight as it stands now
#[derive(Clone, Copy)]
pub struct FightView<'a> {
    cache: &'a SessionCache,
    encounter: &'a CombatEncounter,
    now: GameTime,
}

impl<'a> FightView<'a> {
    pub(super) fn new(cache: &'a SessionCache, now: GameTime) -> Option<Self> {
        let encounter = cache.current_encounter();
        encounter
            .lifecycle
            .is_active()
            .then_some(Self { cache, encounter, now })
    }

    pub fn encounter_id(&self) -> u64 {
        self.encounter.id
    }

    pub fn started_at(&self) -> Option<GameTime> {
        self.encounter.lifecycle.enter_combat_time.map(GameTime::from_log)
    }

    /// Stands still in the grace window after combat
    pub fn elapsed_secs(&self) -> f32 {
        self.encounter
            .lifecycle
            .compute_combat_time_secs(self.now.naive())
            .unwrap_or(0.0)
    }

    /// `None` for trash, and until the boss shows up in the log
    pub fn boss(&self) -> Option<&'a BossEncounterDefinition> {
        self.encounter.active_boss_definition().map(|boss| &boss.def)
    }

    /// Definition id
    pub fn phase(&self) -> Option<&'a str> {
        self.encounter.mechanics.phase()
    }

    /// 0 for one that has not moved
    pub fn counter(&self, id: &str) -> u32 {
        self.encounter.mechanics.counters.get(id).copied().unwrap_or(0)
    }

    pub fn boss_health(&self) -> Vec<OverlayHealthEntry> {
        self.cache.get_boss_health()
    }

    /// Damage, healing and the rest up to now, in no particular order
    pub fn players(&self) -> Vec<PlayerMetrics> {
        calculate_entity_metrics(self.encounter, &self.cache.player_disciplines, self.now.naive())
            .unwrap_or_default()
            .iter()
            .filter(|m| m.entity_type == EntityType::Player)
            .map(|m| m.to_player_metrics())
            .collect()
    }
}
