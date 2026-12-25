use std::ops::Deref;
use std::sync::Arc;

use crate::dsl::{BossEncounterDefinition, BossTimerDefinition};
use crate::encounter::CombatEncounter;
use crate::game_data::{Role, Unknown, difficulty_allows};

pub use baras_types::TimerDisplayTarget;

pub use crate::dsl::Trigger as TimerTrigger;

/// The boss a timer belongs to: its fight, and its part of the timer's preference key
#[derive(Debug)]
pub(crate) struct BossRef {
    pub area_id: i64,
    pub area_name: String,
    pub id: String,
    pub name: String,
}

impl BossRef {
    pub fn of(boss: &BossEncounterDefinition) -> Self {
        Self {
            area_id: boss.area_id,
            area_name: boss.area_name.clone(),
            id: boss.id.clone(),
            name: boss.name.clone(),
        }
    }
}

/// A boss timer as its file has it, ready to run
#[derive(Debug, Clone)]
pub(crate) struct LoadedTimer {
    pub def: BossTimerDefinition,
    pub boss: Arc<BossRef>,
    /// Without a role preference: the definition's (empty = every role)
    pub default_roles: Vec<Role>,
}

impl LoadedTimer {
    pub fn new(def: BossTimerDefinition, boss: Arc<BossRef>) -> Self {
        let default_roles = def
            .roles
            .iter()
            .filter_map(|role| {
                [Role::Tank, Role::Healer, Role::Dps]
                    .into_iter()
                    .find(|r| r.as_str() == role)
            })
            .collect();
        Self {
            def,
            boss,
            default_roles,
        }
    }

    /// In a fight against its boss, at a difficulty and group size it is for
    pub fn runs_in(&self, encounter: &CombatEncounter) -> bool {
        let ident = &encounter.ident;
        let known_size = ident.difficulty.map(|d| d.group_size());
        ident.area_id == Some(self.boss.area_id)
            && encounter
                .active_boss_definition()
                .is_some_and(|boss| boss.id.eq_ignore_ascii_case(&self.boss.id))
            && difficulty_allows(&self.difficulties, ident.difficulty, Unknown::Refused)
            && self.group_size.is_none_or(|size| known_size == Some(size))
    }
}

impl Deref for LoadedTimer {
    type Target = BossTimerDefinition;

    fn deref(&self) -> &BossTimerDefinition {
        &self.def
    }
}

/// The display text, else the timer's own name
pub(crate) fn shown_text(timer: &BossTimerDefinition) -> &str {
    timer.display_text.as_deref().unwrap_or(&timer.name)
}
