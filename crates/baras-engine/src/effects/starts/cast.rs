use super::{Start, StartedBy};
use crate::effects::{CastHolder, DefId, EffectTracker};
use crate::fight::Fight;
use crate::game_time::GameTime;
use crate::log::EntityKind;
use crate::name::Name;
use crate::signal::{EntityRef, Party};

impl EffectTracker {
    pub(in crate::effects) fn handle_ability_cast(
        &mut self,
        ability_id: i64,
        ability_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
        encounter: &Fight,
    ) {
        let ctx = self.players.filter_ctx(encounter);
        let matching: Vec<DefId> = self
            .definitions
            .find_ability_cast_matching(ability_id as u64, Some(ability_name.as_str()))
            .into_iter()
            .filter(|(_, def)| {
                def.trigger
                    .matches_ability(ability_id as u64, Some(ability_name.as_str()))
            })
            .filter(|(_, def)| self.players.matches_filters(&ctx, def, source, target))
            .map(|(id, _)| id)
            .collect();

        for def_id in matching {
            let def = self.definitions.def(def_id);
            let on_raid_frames = def.tracking.on_raid_frames;
            let (holder, cast_target_id) = match def.tracking.cast_holder {
                // Its text names whom the cast was on
                _ if def.is_alert => (target.into(), None),
                // Still shows the name of the cast target
                CastHolder::Caster => {
                    let holder = EntityRef {
                        id: source.id,
                        name: target.name,
                    };
                    (holder, Some(target.id))
                }
                CastHolder::PlayerElseCaster if target.kind != EntityKind::Player => (source.into(), None),
                CastHolder::Target | CastHolder::PlayerElseCaster => (target.into(), None),
            };
            let started = self.start(
                def_id,
                Start {
                    by: StartedBy::Cast,
                    game_id: ability_id,
                    source: source.into(),
                    holder,
                    cast_target_id,
                    ability: ability_name,
                    effect: ability_name,
                    at: timestamp,
                    charges: None,
                },
            );
            // Same raid-frame registration rule as a logged application
            if started && on_raid_frames && self.players.local_id == Some(source.id) {
                self.new_targets.push(holder);
            }
        }
    }
}
