use super::{Start, StartedBy};
use crate::effects::{DefId, EffectTracker};
use crate::fight::Fight;
use crate::game_time::GameTime;
use crate::name::Name;
use crate::signal::Party;

impl EffectTracker {
    /// Those that start when a game effect ends
    pub(in crate::effects) fn start_on_removal(
        &mut self,
        effect_id: i64,
        effect_name: Name,
        ability_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
        encounter: &Fight,
    ) {
        let ctx = self.players.filter_ctx(encounter);
        let matching: Vec<DefId> = self
            .definitions
            .find_matching(effect_id as u64, Some(effect_name.as_str()))
            .into_iter()
            .filter(|(_, def)| {
                def.trigger
                    .matches_effect_removed(effect_id as u64, Some(effect_name.as_str()))
            })
            .filter(|(_, def)| self.players.matches_filters(&ctx, def, source, target))
            .map(|(id, _)| id)
            .collect();

        for def_id in matching {
            self.start(
                def_id,
                Start {
                    by: StartedBy::Removed,
                    game_id: effect_id,
                    source: source.into(),
                    holder: target.into(),
                    cast_target_id: None,
                    ability: ability_name,
                    effect: effect_name,
                    at: timestamp,
                    charges: None,
                },
            );
        }
    }
}
