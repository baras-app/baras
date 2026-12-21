//! PvP logs don't record teams: factions are inferred transitively from player-to-player damage (crosses factions)
//! and healing (stays within one), seeded by the local player. Once classified, a player stays classified for the
//! match.

use std::sync::Arc;

use hashbrown::HashMap;

pub use baras_types::PvpFaction;

use serde::{Deserialize, Serialize};

use crate::combat_log::{CombatEvent, EntityType};
use crate::game_data::effect_id;

/// Decided the moment one team is fully dead (no battle rezzes in PvP, so a full team wipe is final).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PvpOutcome {
    Win,
    Loss,
    Unknown,
}

/// Arc-shared so FilterContexts can hold a cheap clone across mutable-cache borrows.
pub type PvpFactionMap = HashMap<i64, PvpFaction>;

#[derive(Debug, Clone, Default)]
pub struct PvpFactionTracker {
    factions: Arc<PvpFactionMap>,
}

impl PvpFactionTracker {
    pub fn observe(&mut self, event: &CombatEvent, local_player_id: i64) {
        let is_damage = event.effect.effect_id == effect_id::DAMAGE;
        if !is_damage && event.effect.effect_id != effect_id::HEAL {
            return;
        }

        let src = &event.source_entity;
        let tgt = &event.target_entity;
        if src.entity_type != EntityType::Player
            || tgt.entity_type != EntityType::Player
            || src.log_id == tgt.log_id
            || src.log_id == 0
            || tgt.log_id == 0
            || local_player_id == 0
        {
            return;
        }

        self.observe_pair(src.log_id, tgt.log_id, is_damage, local_player_id);
    }

    /// When exactly one endpoint is known, the other is classified. Also used by the query layer to replay stored
    /// events.
    pub(crate) fn observe_pair(&mut self, src_id: i64, tgt_id: i64, is_damage: bool, local_player_id: i64) {
        let src = self.faction_of(src_id, local_player_id);
        let tgt = self.faction_of(tgt_id, local_player_id);

        match (src, tgt) {
            (Some(known), None) => {
                let f = if is_damage { known.opposite() } else { known };
                Arc::make_mut(&mut self.factions).insert(tgt_id, f);
            }
            (None, Some(known)) => {
                let f = if is_damage { known.opposite() } else { known };
                Arc::make_mut(&mut self.factions).insert(src_id, f);
            }
            // Both known (nothing to learn) or both unknown (no anchor yet)
            _ => {}
        }
    }

    /// The local player is always friendly.
    pub fn faction_of(&self, entity_id: i64, local_player_id: i64) -> Option<PvpFaction> {
        if entity_id == local_player_id {
            return Some(PvpFaction::Friendly);
        }
        self.factions.get(&entity_id).copied()
    }

    pub fn map(&self) -> &PvpFactionMap {
        &self.factions
    }

    pub fn share(&self) -> Arc<PvpFactionMap> {
        Arc::clone(&self.factions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: i64 = 1;

    #[test]
    fn local_player_damage_and_heal_seed_factions() {
        let mut t = PvpFactionTracker::default();
        t.observe_pair(LOCAL, 2, true, LOCAL); // local damages 2 → enemy
        t.observe_pair(LOCAL, 3, false, LOCAL); // local heals 3 → friend
        assert_eq!(t.faction_of(2, LOCAL), Some(PvpFaction::Enemy));
        assert_eq!(t.faction_of(3, LOCAL), Some(PvpFaction::Friendly));
    }

    #[test]
    fn transitive_inference_through_known_players() {
        let mut t = PvpFactionTracker::default();
        t.observe_pair(LOCAL, 2, true, LOCAL); // 2 = enemy
        t.observe_pair(2, 4, false, LOCAL); // enemy heals 4 → enemy
        t.observe_pair(2, 5, true, LOCAL); // enemy damages 5 → friend
        t.observe_pair(5, 6, false, LOCAL); // friend heals 6 → friend
        t.observe_pair(6, 7, true, LOCAL); // friend damages 7 → enemy
        assert_eq!(t.faction_of(4, LOCAL), Some(PvpFaction::Enemy));
        assert_eq!(t.faction_of(5, LOCAL), Some(PvpFaction::Friendly));
        assert_eq!(t.faction_of(6, LOCAL), Some(PvpFaction::Friendly));
        assert_eq!(t.faction_of(7, LOCAL), Some(PvpFaction::Enemy));
    }

    #[test]
    fn reverse_inference_classifies_unknown_source() {
        let mut t = PvpFactionTracker::default();
        t.observe_pair(8, LOCAL, true, LOCAL); // 8 damages local → enemy
        t.observe_pair(9, LOCAL, false, LOCAL); // 9 heals local → friend
        assert_eq!(t.faction_of(8, LOCAL), Some(PvpFaction::Enemy));
        assert_eq!(t.faction_of(9, LOCAL), Some(PvpFaction::Friendly));
    }

    #[test]
    fn classification_is_sticky_and_unknown_pairs_learn_nothing() {
        let mut t = PvpFactionTracker::default();
        t.observe_pair(10, 11, true, LOCAL); // both unknown → nothing
        assert_eq!(t.faction_of(10, LOCAL), None);
        assert_eq!(t.faction_of(11, LOCAL), None);

        t.observe_pair(LOCAL, 10, false, LOCAL); // 10 = friend
        t.observe_pair(11, 10, true, LOCAL); // 11 damages friend → enemy
        t.observe_pair(LOCAL, 11, false, LOCAL); // would say friend — ignored, both known
        assert_eq!(t.faction_of(11, LOCAL), Some(PvpFaction::Enemy));
    }
}
