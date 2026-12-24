use std::ops::Deref;

use hashbrown::HashMap;

use super::LoadedBoss;
use crate::game_data::lookup_boss;

/// One area's boss definitions, with `is_boss` of every NPC they list
#[derive(Debug, Default)]
pub struct AreaBosses {
    bosses: Vec<LoadedBoss>,
    boss_flags: HashMap<i64, bool>,
}

impl AreaBosses {
    /// Whether damage to an NPC counts as boss damage. An NPC the definitions don't list is no boss; the
    /// hardcoded table covers areas without definitions only.
    pub(crate) fn is_boss_npc(&self, npc_id: i64) -> bool {
        if self.boss_flags.is_empty() {
            lookup_boss(npc_id).is_some()
        } else {
            self.boss_flags.get(&npc_id).copied().unwrap_or(false)
        }
    }
}

impl From<Vec<LoadedBoss>> for AreaBosses {
    fn from(bosses: Vec<LoadedBoss>) -> Self {
        let mut boss_flags = HashMap::new();
        for entity in bosses.iter().flat_map(|def| &def.entities) {
            for &id in &entity.ids {
                // An id two entities share is a boss if either one is
                *boss_flags.entry(id).or_insert(false) |= entity.is_boss;
            }
        }
        Self { bosses, boss_flags }
    }
}

impl Deref for AreaBosses {
    type Target = [LoadedBoss];

    fn deref(&self) -> &[LoadedBoss] {
        &self.bosses
    }
}
