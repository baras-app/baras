use super::{Start, StartedBy};
use crate::effects::{DefId, EffectDefinition, EffectTracker};
use crate::fight::Fight;
use crate::game_time::GameTime;
use crate::log::EntityKind;
use crate::name::Name;
use crate::signal::Party;

impl EffectTracker {
    /// Damage or healing
    pub(in crate::effects) fn handle_hit(
        &mut self,
        ability_id: i64,
        ability_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
        encounter: &Fight,
        trigger_check: impl Fn(&EffectDefinition) -> bool,
    ) {
        let ctx = self.players.filter_ctx(encounter);
        let matching: Vec<DefId> = self
            .definitions
            .find_ability_cast_matching(ability_id as u64, Some(ability_name.as_str()))
            .into_iter()
            .filter(|(_, def)| trigger_check(def))
            .filter(|(_, def)| self.players.matches_filters(&ctx, def, source, target))
            .map(|(id, _)| id)
            .collect();

        for def_id in matching {
            let on_raid_frames = self.definitions.def(def_id).tracking.on_raid_frames;
            let started = self.start(
                def_id,
                Start {
                    by: StartedBy::Hit,
                    game_id: ability_id,
                    source: source.into(),
                    holder: target.into(),
                    cast_target_id: None,
                    ability: ability_name,
                    effect: ability_name,
                    at: timestamp,
                    charges: None,
                },
            );
            if started
                && on_raid_frames
                && target.kind == EntityKind::Player
                && self.players.local_id == Some(source.id)
            {
                self.new_targets.push(target.into());
            }
        }
    }
}
