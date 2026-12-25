use std::time::Duration;

use super::PendingDotRefresh;
use crate::effects::active::LogNames;
use crate::effects::{ActiveEffect, DefId, EffectKey, EffectTracker, LoadedEffect, RefreshTrigger};
use crate::fight::Fight;
use crate::game_time::GameTime;
use crate::log::EntityKind;
use crate::name::Name;
use crate::signal::{EntityRef, Party};

impl EffectTracker {
    /// Raid frame effects are also created here when the initial application was missed (late registration).
    pub(in crate::effects) fn refresh_effects_by_action(
        &mut self,
        ability_id: i64,
        ability_name: Name,
        source: Party,
        target: Party,
        timestamp: GameTime,
        encounter: &Fight,
        trigger_type: RefreshTrigger,
        is_immune_or_resist: bool,
    ) {
        let Party {
            id: source_id,
            name: source_name,
            ..
        } = source;
        let Party {
            id: target_id,
            kind: target_entity_type,
            name: target_name,
            ..
        } = target;
        // AoE casts (target 0): ongoing DOT ticks on other targets look identical to first ticks from the new
        // cast, so skip refresh detection; new applications still come through ApplyEffect.
        if target_id == 0 {
            return;
        }

        let is_player = target_entity_type == EntityKind::Player;

        let action_name_str = ability_name.as_str();
        let candidates = self
            .definitions
            .find_refreshable_by(ability_id as u64, Some(action_name_str));
        if candidates.is_empty() {
            return;
        }

        let local_player_id = self.players.local_id;
        let current_target_id = self.players.local_target_id();
        let ctx = self.players.filter_ctx(encounter);

        let can_register = is_player && self.players.may_need_frame(source_id, target_id, encounter);

        struct RefreshableEffect<'a> {
            def_id: DefId,
            def: &'a LoadedEffect,
            duration: Option<Duration>,
            min_stacks: Option<u8>,
            defer_to_first_damage: bool,
            self_only: bool,
        }

        let local_discipline = self.players.local_discipline;

        // Single-instance defs refreshable by this ability (local and `_others`), collected before source
        // filters keep only one.
        let single_instance_ids: Vec<DefId> = candidates
            .iter()
            .filter(|(_, d)| d.single_instance_per_target)
            .map(|(id, _)| *id)
            .collect();

        let refreshable_defs: Vec<_> = candidates
            .into_iter()
            .filter(|(_, def)| def.matches_discipline(local_discipline.as_ref()))
            .filter_map(|(def_id, def)| {
                if !self.players.source_ok(&ctx, def, source) {
                    return None;
                }
                // Explicit self-buffs (target filter `local_player`) live on the caster, whoever the ability hit; else
                // the hit target's own instance. A friendly cast with an NPC targeted lands on the caster (tab-target).
                let self_only = if def.target_filter().is_local_player() {
                    if !self.players.target_ok(&ctx, def, source) {
                        return None;
                    }
                    target_id != source_id
                } else if self.players.target_ok(&ctx, def, target) {
                    false
                } else if target_id != source_id
                    && target_entity_type != EntityKind::Player
                    && self.players.target_ok(&ctx, def, source)
                {
                    true
                } else {
                    return None;
                };
                Some((def_id, def, self_only))
            })
            .filter_map(|(def_id, def, self_only)| {
                let refresh_ability = def.find_refresh_ability(ability_id as u64, Some(action_name_str))?;

                if refresh_ability.trigger() != trigger_type {
                    return None;
                }

                if is_immune_or_resist && refresh_ability.ignore_immune_resist() {
                    return None;
                }

                Some(RefreshableEffect {
                    def_id,
                    def,
                    duration: self.timing.duration(def, timestamp),
                    min_stacks: refresh_ability.min_stacks(),
                    defer_to_first_damage: refresh_ability.refresh_on_first_damage(def.tracking.refreshes_on_hit),
                    self_only,
                })
            })
            .collect();

        for r in refreshable_defs {
            // A self-only match keys on the caster; the fallback key below then
            // collapses to the primary key and late creation is skipped.
            let (target_id, target_name) = if r.self_only {
                (source_id, source_name)
            } else {
                (target_id, target_name)
            };

            // Deferred refreshes are consumed when this ability's damage lands; AoE refreshes go through the
            // separate AoE damage correlation path.
            if trigger_type == RefreshTrigger::Activation && r.defer_to_first_damage && !r.self_only {
                self.pending.dot = Some(PendingDotRefresh {
                    ability_id,
                    source_id,
                    timestamp,
                    // The game logs a TargetSet on self alongside a fresh application,
                    // so a self snapshot carries no information — fall back to first damage.
                    target_id: current_target_id.filter(|&t| t != 0 && Some(t) != local_player_id),
                });
                continue;
            }

            // Single-instance buffs (Kolto Shell, Trauma Probe): the recast may refresh any caster's instance.
            // Untracked: the instance may predate the log, so don't fabricate one with wrong credit; only register
            // the target. ApplyEffect or ModifyCharges creates the real instance.
            if r.def.single_instance_per_target {
                let existing =
                    Self::find_single_instance_effect(&mut self.active_effects, &single_instance_ids, target_id);
                if let Some(effect) = existing.filter(|e| !e.is_removed()) {
                    if let Some(min_stacks) = r.min_stacks
                        && effect.stacks < min_stacks
                    {
                        continue;
                    }
                    effect.refresh(timestamp, r.duration);
                }
                if r.def.tracking.on_raid_frames && can_register {
                    self.new_targets.push(EntityRef {
                        id: target_id,
                        name: target_name,
                    });
                }
                continue;
            }

            let key = EffectKey::for_scope(r.def_id, r.def.refresh_scope, source_id, target_id);
            // NPC target: also try source_id, for self-cast abilities (e.g. Dark Ward) resolved to the combat
            // target. Player targets are intentional (heals).
            let fallback_key = if target_id != source_id && target_entity_type != EntityKind::Player {
                Some(EffectKey::for_scope(
                    r.def_id,
                    r.def.refresh_scope,
                    source_id,
                    source_id,
                ))
            } else {
                None
            };

            let matched_key = if self.active_effects.contains_key(&key) {
                Some(key)
            } else {
                fallback_key.filter(|k| self.active_effects.contains_key(k))
            };

            if let Some(effect) = matched_key.and_then(|k| self.active_effects.get_mut(&k)) {
                // EffectRemoved is authoritative; only timer_expired effects (grace period) can be refreshed.
                if effect.is_removed() {
                    continue;
                }

                if let Some(min_stacks) = r.min_stacks
                    && effect.stacks < min_stacks
                {
                    continue;
                }

                effect.refresh(timestamp, r.duration);

                if r.def.tracking.on_raid_frames && can_register {
                    self.new_targets.push(EntityRef {
                        id: target_id,
                        name: target_name,
                    });
                }
            } else if r.def.tracking.on_raid_frames && !r.self_only {
                // No existing effect means 0 stacks, which can't satisfy min_stacks: no late registration.
                if r.min_stacks.is_some() {
                    continue;
                }
                let mut effect = ActiveEffect::from_definition(
                    r.def,
                    ability_id as u64,
                    (source_id, target_id),
                    LogNames {
                        source: source_name,
                        target: target_name,
                        ability: ability_name,
                        effect: ability_name,
                    },
                    timestamp,
                    r.duration,
                );

                if let Some(charges) = r.def.default_charges {
                    effect.set_stacks(charges);
                }

                self.active_effects.insert(key, effect);

                if r.def.tracking.on_raid_frames && can_register {
                    self.new_targets.push(EntityRef {
                        id: target_id,
                        name: target_name,
                    });
                }
            }
        }
    }
}
