use super::{Start, StartedBy};
use crate::effects::{DefId, EffectTracker};
use crate::fight::Fight;
use crate::game_time::GameTime;
use crate::log::EntityKind;
use crate::name::Name;
use crate::signal::Party;

impl EffectTracker {
    /// Those that start when the stacks of a game effect change
    pub(in crate::effects) fn start_on_charges(
        &mut self,
        effect_id: i64,
        effect_name: Name,
        ability_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
        charges: u8,
        encounter: &Fight,
    ) {
        let (id, name) = (effect_id as u64, Some(effect_name.as_str()));
        let seen = self.last_seen_charges.get(&(effect_id, source.id, target.id));
        let old = seen.map_or(charges, |seen| seen.count);
        // One gain logged twice counts once
        let is_part_of_apply = seen.is_some_and(|seen| seen.applied_at == Some(timestamp));

        let ctx = self.players.filter_ctx(encounter);
        let matching: Vec<DefId> = (self.definitions.find_matching(id, name).into_iter())
            .filter(|(_, def)| !(is_part_of_apply && def.trigger.matches_effect_applied(id, name)))
            .filter(|(_, def)| {
                self.players.is_started_by(&ctx, def, source, target, |trigger| {
                    trigger.matches_charges_changed(id, name, old, charges)
                })
            })
            .map(|(id, _)| id)
            .collect();

        let mut needs_frame = false;
        for def_id in matching {
            let on_raid_frames = self.definitions.def(def_id).tracking.on_raid_frames;
            needs_frame |= self.start(
                def_id,
                Start {
                    by: StartedBy::Applied,
                    game_id: effect_id,
                    source: source.into(),
                    holder: target.into(),
                    cast_target_id: None,
                    ability: ability_name,
                    effect: effect_name,
                    at: timestamp,
                    charges: Some(charges),
                },
            ) && on_raid_frames;
        }
        if needs_frame && self.players.local_id == Some(source.id) && target.kind == EntityKind::Player {
            self.new_targets.push(target.into());
        }
    }
}
