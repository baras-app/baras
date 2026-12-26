use baras_types::{Build, Running};

use super::Players;

impl Players {
    pub(in crate::effects) fn local_build(&self) -> Build<'_> {
        Build {
            discipline: self.local_discipline,
            picks: self.local_discipline.and_then(|d| self.talents.get(&d)),
            is_pvp: self.is_pvp,
            running: Some(self.running_for(self.local_id)),
        }
    }

    pub(in crate::effects) fn build_of(&self, player_id: i64) -> Build<'_> {
        if self.local_id == Some(player_id) {
            return self.local_build();
        }
        Build {
            discipline: self.disciplines.get(&player_id).copied(),
            picks: None,
            is_pvp: self.is_pvp,
            running: Some(self.running_for(Some(player_id))),
        }
    }

    fn running_for(&self, player_id: Option<i64>) -> Running<'_> {
        let target = player_id.and_then(|id| self.targets.get(&id));
        Running {
            effects: &self.game_effects,
            player_id,
            target_id: target.map(|target| target.id),
            hit_target_id: None,
        }
    }
}
