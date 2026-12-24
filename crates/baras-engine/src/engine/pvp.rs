use baras_types::PvpFaction;

use crate::encounter::roster::player_states;
use crate::encounter::{CombatEncounter, EncounterState, PlayerState, PvpOutcome, PvpScore};
use crate::game_data::PvpAreaKind;
use crate::session::SessionCache;

/// What only a PvP fight has
#[derive(Clone, Copy)]
pub struct PvpView<'a> {
    cache: &'a SessionCache,
    encounter: &'a CombatEncounter,
    kind: PvpAreaKind,
}

impl<'a> PvpView<'a> {
    pub(super) fn new(cache: &'a SessionCache, encounter: &'a CombatEncounter) -> Option<Self> {
        let kind = encounter.pvp_kind()?;
        Some(Self { cache, encounter, kind })
    }

    pub fn kind(&self) -> PvpAreaKind {
        self.kind
    }

    /// Of the player who logs. Medals are the match's, also in a round of an arena
    pub fn score(&self) -> PvpScore {
        let mut score = self.encounter.pvp.score.counters();
        if self.encounter.lifecycle.state == EncounterState::InCombat {
            score.medals = self.cache.pvp_medals;
        }
        score
    }

    /// Seen from the player who logs. None until the log has shown it: it names no teams
    pub fn faction_of(&self, player_id: i64) -> Option<PvpFaction> {
        self.encounter.pvp.factions.faction_of(player_id, self.cache.player.id)
    }

    /// Of an arena round, from the moment a whole team is dead
    pub fn outcome(&self) -> Option<PvpOutcome> {
        self.encounter.pvp.arena_outcome
    }

    /// The match ended with this round
    pub fn ends_match(&self) -> bool {
        self.encounter.pvp.match_end
    }

    pub fn team_size(&self) -> usize {
        match self.kind {
            PvpAreaKind::Arena => 4,
            PvpAreaKind::Warzone => 8,
        }
    }

    /// At most one team, in the order they showed up: of more, those not seen for longest have left the match
    pub fn enemies(&self) -> Vec<PlayerState<'a>> {
        let mut enemies = player_states(self.encounter, &self.cache.player_disciplines, self.cache.player.id);
        enemies.retain(|player| player.faction == Some(PvpFaction::Enemy));
        if enemies.len() > self.team_size() {
            enemies.sort_unstable_by_key(|player| std::cmp::Reverse((player.last_seen_at, player.id)));
            enemies.truncate(self.team_size());
            enemies.sort_unstable_by_key(|player| (player.first_seen_at, player.id));
        }
        enemies
    }
}
