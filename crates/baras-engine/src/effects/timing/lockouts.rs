use std::collections::HashMap;

use crate::effects::{DefId, EffectKey};
use crate::game_time::GameTime;

/// When a start, or a modifier by its place in the list, last fired. Not on the running effect: it has to outlast it
#[derive(Debug, Default)]
pub(in crate::effects) struct Lockouts {
    last_fired: HashMap<(EffectKey, Option<usize>), GameTime>,
}

impl Lockouts {
    /// False while locked out. `since` counts as a firing too
    pub(super) fn fire(
        &mut self,
        what: (EffectKey, Option<usize>),
        secs: Option<f32>,
        since: Option<GameTime>,
        at: GameTime,
    ) -> bool {
        let Some(secs) = secs else { return true };
        let last = self.last_fired.get(&what).copied().max(since);
        if last.is_some_and(|last| ((at - last).num_milliseconds() as f32) < secs * 1000.0) {
            return false;
        }
        self.last_fired.insert(what, at);
        true
    }

    /// `None` for a definition that is gone
    pub(in crate::effects) fn renumber(&mut self, new_id: impl Fn(DefId) -> Option<DefId>) {
        self.last_fired = std::mem::take(&mut self.last_fired)
            .into_iter()
            .filter_map(|((key, modifier), at)| {
                let def = new_id(key.def)?;
                Some(((EffectKey { def, ..key }, modifier), at))
            })
            .collect();
    }

    pub(in crate::effects) fn clear(&mut self) {
        self.last_fired.clear();
    }
}
