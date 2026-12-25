use baras_types::Build;

use super::Players;

impl Players {
    pub(in crate::effects) fn local_build(&self) -> Build<'_> {
        Build {
            discipline: self.local_discipline,
            talents: self.local_discipline.and_then(|d| self.talents.get(&d)),
        }
    }

    pub(in crate::effects) fn build_of(&self, player_id: i64) -> Build<'_> {
        if self.local_id == Some(player_id) {
            return self.local_build();
        }
        Build {
            discipline: self.disciplines.get(&player_id).copied(),
            talents: None,
        }
    }
}
