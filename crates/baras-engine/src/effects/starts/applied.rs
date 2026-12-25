use super::{Start, StartedBy};
use crate::effects::active::{single_instance, single_instance_group};
use crate::effects::{DefId, EffectKey, EffectTracker};
use crate::fight::Fight;
use crate::game_time::GameTime;
use crate::log::EntityKind;
use crate::name::Name;
use crate::signal::Party;

impl EffectTracker {
    pub(in crate::effects) fn handle_effect_applied(
        &mut self,
        effect_id: i64,
        effect_name: Name,
        ability_id: i64,
        ability_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
        charges: Option<u8>,
        encounter: &Fight,
    ) {
        if self.players.local_id == Some(target.id) {
            self.timing.buffs.on_applied(effect_id, charges, timestamp);
        }

        let ctx = self.players.filter_ctx(encounter);
        let candidates = self
            .definitions
            .find_matching(effect_id as u64, Some(effect_name.as_str()));
        let group = single_instance_group(&candidates);
        let matching: Vec<DefId> = candidates
            .into_iter()
            .filter(|(_, def)| {
                def.trigger
                    .matches_effect_applied(effect_id as u64, Some(effect_name.as_str()))
            })
            .filter(|(_, def)| self.players.matches_filters(&ctx, def, source, target))
            .map(|(id, _)| id)
            .collect();

        let start = Start {
            by: StartedBy::Applied,
            game_id: effect_id,
            source: source.into(),
            holder: target.into(),
            cast_target_id: None,
            ability: ability_name,
            effect: effect_name,
            at: timestamp,
            charges,
        };
        let mut needs_frame = false;
        for def_id in matching {
            let def = self.definitions.def(def_id);
            let on_raid_frames = def.tracking.on_raid_frames;
            if def.is_alert {
                self.start(def_id, start);
                continue;
            }

            let key = EffectKey::for_scope(def_id, def.refresh_scope, source.id, target.id);
            // Single-instance buffs (Kolto Shell, Trauma Probe): one instance per target across all sources; a second
            // caster's apply refreshes it and the original caster keeps credit. Looked up in both directions.
            if def.single_instance_per_target
                && let Some(existing) = single_instance(&mut self.active_effects, &group, target.id)
                && !existing.is_removed()
            {
                if !self.timing.may_start(key, def, timestamp) {
                    continue;
                }
                let caster_id = existing.source_entity_id;
                existing.buff_secs = self.players.build_of(caster_id).buff_secs(&def.modifiers);
                let duration = (self.timing).duration(def, &self.players, caster_id, timestamp, existing.buff_secs);
                existing.refresh(timestamp, duration);
                if let Some(c) = charges {
                    existing.set_stacks(c);
                }
                if on_raid_frames
                    && target.kind == EntityKind::Player
                    && self.players.may_need_frame(source.id, target.id, encounter)
                {
                    self.new_targets.push(target.into());
                }
                continue;
            }

            if let Some(existing) = self.active_effects.get_mut(&key) {
                if def.tracking.refreshes_on_hit {
                    if existing.is_removed() && !self.timing.may_start(key, def, timestamp) {
                        continue;
                    }
                    existing.move_to(target.into(), def);
                    existing.buff_secs = self.players.build_of(source.id).buff_secs(&def.modifiers);
                    if existing.is_removed() {
                        // RemoveEffect came first; EffectApplied is authoritative for new applications.
                        let duration =
                            (self.timing).duration(def, &self.players, source.id, timestamp, existing.buff_secs);
                        existing.refresh(timestamp, duration);
                        self.pending.clear_dot(ability_id, target.id);
                    } else {
                        // Duration waits for a DamageTaken confirming a real hit; touching
                        // last_refreshed_at lets the 1s stale-removal guard cover the old
                        // DOT instance's incoming EffectRemoved.
                        existing.last_refreshed_at = timestamp;
                        if let Some(c) = charges {
                            existing.set_stacks(c);
                        }
                    }
                    continue;
                }
                if existing.last_refreshed_at == timestamp {
                    if let Some(c) = charges {
                        existing.set_stacks(c);
                    }
                    continue;
                }
            } else if def.tracking.refreshes_on_hit {
                // A logged application is authoritative: drop any deferred refresh for
                // this cast so a bystander's tick can't claim it afterwards.
                self.pending.clear_dot(ability_id, target.id);
            }
            needs_frame |= self.start(def_id, start) && on_raid_frames;
        }

        // Only when a raid-frame effect was created or refreshed: a tracked buff (e.g. a stim re-applied at
        // zone-in) must not claim a slot. Players only.
        if needs_frame && self.players.local_id == Some(source.id) && target.kind == EntityKind::Player {
            self.new_targets.push(target.into());
        }
    }
}
