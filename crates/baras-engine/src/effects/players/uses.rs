use std::collections::HashMap;

use baras_types::AbilitySelector;

use crate::game_data::{cast_secs, is_cast};
use crate::game_time::GameTime;
use crate::name::Name;

/// The line that ends a cast comes at most this long after its full cast time
const LATE_MS: f32 = 1000.0;

/// When each player last used the abilities that conditions ask about
#[derive(Debug, Default)]
pub(super) struct Uses(HashMap<(i64, i64), (Name, GameTime)>);

impl Uses {
    pub(super) fn used(&mut self, player_id: i64, ability_id: i64, name: Name, at: GameTime) {
        self.0.insert((player_id, ability_id), (name, at));
    }

    /// Takes back the use whose cast did not finish and gives its name. None for a channel, which did happen, and for
    /// a line without a cast of its own: who interrupts an NPC logs it with the NPC's ability
    pub(super) fn cut_short(&mut self, player_id: i64, ability_id: i64, at: GameTime) -> Option<Name> {
        let key = (player_id, ability_id);
        let (name, used_at) = *self.0.get(&key)?;
        let cast_ms = cast_secs(ability_id).filter(|_| is_cast(ability_id))? * 1000.0;
        if (at - used_at).num_milliseconds() as f32 > cast_ms + LATE_MS {
            return None;
        }
        self.0.remove(&key);
        Some(name)
    }

    pub(super) fn has_used(&self, player: i64, abilities: &[AbilitySelector], within_secs: f32, now: GameTime) -> bool {
        self.0.iter().any(|((player_id, ability_id), (name, at))| {
            *player_id == player
                && (now - *at).num_milliseconds() as f32 <= within_secs * 1000.0
                && (abilities.iter()).any(|s| s.matches(*ability_id as u64, Some(name.as_str())))
        })
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
}
