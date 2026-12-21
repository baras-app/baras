use super::*;

impl EffectTracker {
    pub(super) fn handle_effect_applied(
        &mut self,
        effect_id: i64,
        effect_name: IStr,
        action_id: i64,
        action_name: IStr,
        source_id: i64,
        source_name: IStr,
        source_entity_type: EntityType,
        source_npc_id: i64,
        target_id: i64,
        target_name: IStr,
        target_entity_type: EntityType,
        target_npc_id: i64,
        timestamp: NaiveDateTime,
        charges: Option<u8>,
        encounter: &crate::encounter::CombatEncounter,
    ) {
        let local_player_id = self.local_player_id;

        if local_player_id == Some(target_id) {
            self.alacrity_buffs.on_applied(effect_id, charges, timestamp);
        }

        let source_info = EntityInfo {
            id: source_id,
            npc_id: source_npc_id,
            entity_type: source_entity_type,
            name: source_name,
        };
        let target_info = EntityInfo {
            id: target_id,
            npc_id: target_npc_id,
            entity_type: target_entity_type,
            name: target_name,
        };
        let ctx = self.filter_ctx(encounter);

        let effect_name_str = crate::context::resolve(effect_name);

        let all_matches = self.definitions.find_matching(effect_id as u64, Some(effect_name_str));

        let single_instance_ids: Vec<DefId> = all_matches
            .iter()
            .filter(|(_, d)| d.single_instance_per_target)
            .map(|(id, _)| *id)
            .collect();

        let matching_defs: Vec<_> = all_matches
            .into_iter()
            .filter(|(_, def)| def.is_effect_applied_trigger())
            .filter(|(_, def)| self.matches_filters(&ctx, def, source_info, target_info))
            .collect();

        let is_from_local = local_player_id == Some(source_id);
        let names = LogNames {
            source: source_name,
            target: target_name,
            ability: action_name,
            effect: effect_name,
        };
        let mut should_register = false;
        let mut pending_alerts: Vec<FiredAlert> = Vec::new();

        for (def_id, def) in matching_defs {
            if def.is_alert {
                pending_alerts.push(alerts::instant(def, timestamp, names, charges.unwrap_or(1)));
                continue;
            }

            let key = EffectKey::for_scope(def_id, def.refresh_scope, source_id, target_id);

            let duration = self.effective_duration(def, timestamp);

            // Single-instance buffs (Kolto Shell, Trauma Probe): one instance per target across all sources; a second
            // caster's apply refreshes it and the original caster keeps credit. Looked up in both directions.
            if def.single_instance_per_target
                && let Some(existing) =
                    Self::find_single_instance_effect(&mut self.active_effects, &single_instance_ids, target_id)
                && !existing.is_removed()
            {
                existing.refresh(timestamp, duration);
                if let Some(c) = charges {
                    existing.set_stacks(c);
                }
                if def.display_targets.contains(&DisplayTarget::RaidFrames)
                    && target_entity_type == EntityType::Player
                    && Self::can_register_target(local_player_id, source_id, target_id, encounter)
                {
                    self.new_targets.push(NewTargetInfo {
                        entity_id: target_id,
                        name: target_name,
                    });
                }
                continue;
            }

            if let Some(existing) = self.active_effects.get_mut(&key) {
                if def.display_targets.contains(&DisplayTarget::DotTracker) {
                    if existing.is_removed() {
                        // RemoveEffect came first; EffectApplied is authoritative for new applications.
                        existing.refresh(timestamp, duration);
                        Self::clear_pending_dot_refresh(&mut self.pending_dot_refresh, action_id, target_id);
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

                if def.ignore_refreshes && existing.is_in_base_duration(timestamp) {
                    continue;
                }

                existing.refresh(timestamp, duration);
                if let Some(c) = charges {
                    existing.set_stacks(c);
                }
                should_register |= def.display_targets.contains(&DisplayTarget::RaidFrames);

                pending_alerts.extend(alerts::on_apply(def, timestamp, names, charges.unwrap_or(1)));
            } else {
                // A logged application is authoritative: drop any deferred refresh for
                // this cast so a bystander's tick can't claim it afterwards.
                if def.display_targets.contains(&DisplayTarget::DotTracker) {
                    Self::clear_pending_dot_refresh(&mut self.pending_dot_refresh, action_id, target_id);
                }
                let mut effect = ActiveEffect::from_definition(
                    def,
                    effect_id as u64,
                    (source_id, target_id),
                    names,
                    timestamp,
                    duration,
                );

                if let Some(c) = charges {
                    effect.set_stacks(c);
                }

                self.active_effects.insert(key, effect);
                should_register |= def.display_targets.contains(&DisplayTarget::RaidFrames);

                pending_alerts.extend(alerts::on_apply(def, timestamp, names, charges.unwrap_or(1)));
            }
        }

        self.fired_alerts.extend(pending_alerts);

        // Only when a raid-frame effect was created or refreshed: a tracked buff (e.g. a stim re-applied at
        // zone-in) must not claim a slot. Players only.
        if should_register && is_from_local && target_entity_type == EntityType::Player {
            self.new_targets.push(NewTargetInfo {
                entity_id: target_id,
                name: target_name,
            });
        }
    }

    pub(super) fn handle_effect_removed(
        &mut self,
        effect_id: i64,
        effect_name: IStr,
        action_name: IStr,
        source_id: i64,
        source_entity_type: EntityType,
        source_name: IStr,
        source_npc_id: i64,
        target_id: i64,
        target_entity_type: EntityType,
        target_name: IStr,
        target_npc_id: i64,
        timestamp: NaiveDateTime,
        encounter: &crate::encounter::CombatEncounter,
    ) {
        let local_player_id = self.local_player_id;

        if local_player_id == Some(target_id) {
            self.alacrity_buffs.on_removed(effect_id);
        }

        let source_info = EntityInfo {
            id: source_id,
            npc_id: source_npc_id,
            entity_type: source_entity_type,
            name: source_name,
        };
        let target_info = EntityInfo {
            id: target_id,
            npc_id: target_npc_id,
            entity_type: target_entity_type,
            name: target_name,
        };
        let ctx = self.filter_ctx(encounter);

        let effect_name_str = crate::context::resolve(effect_name);

        let matching_defs: Vec<_> = self
            .definitions
            .find_matching(effect_id as u64, Some(effect_name_str))
            .into_iter()
            .collect();

        // A merged single-instance keeps the original caster's key, which may not match this signal's source.
        let single_instance_ids: Vec<DefId> = matching_defs
            .iter()
            .filter(|(_, d)| d.single_instance_per_target)
            .map(|(id, _)| *id)
            .collect();

        let names = LogNames {
            source: source_name,
            target: target_name,
            ability: action_name,
            effect: effect_name,
        };
        for &(def_id, def) in &matching_defs {
            let key = EffectKey::for_scope(def_id, def.refresh_scope, source_id, target_id);

            if def.is_effect_applied_trigger() {
                let is_cooldown = def.display_targets.contains(&DisplayTarget::Cooldowns)
                    || def.display_targets.contains(&DisplayTarget::CooldownsB);
                if def.ignore_effect_removed || is_cooldown {
                    continue;
                }
                let matched = if self.active_effects.contains_key(&key) {
                    self.active_effects.get_mut(&key)
                } else if def.single_instance_per_target {
                    Self::find_single_instance_effect(&mut self.active_effects, &single_instance_ids, target_id)
                } else {
                    None
                };
                if let Some(effect) = matched {
                    // DOT reapplication logs the old instance's RemoveEffect up to ~1s after ApplyEffect: ignore it.
                    let since_refresh_ms = timestamp
                        .signed_duration_since(effect.last_refreshed_at)
                        .num_milliseconds();
                    if since_refresh_ms > 1000 {
                        effect.confirm_removed();
                    }
                }
            } else if def.is_effect_removed_trigger() && self.matches_filters(&ctx, def, source_info, target_info) {
                if def.is_alert {
                    self.fired_alerts.push(alerts::instant(def, timestamp, names, 1));
                    continue;
                }

                let duration = self.effective_duration(def, timestamp);
                let effect = ActiveEffect::from_definition(
                    def,
                    effect_id as u64,
                    (source_id, target_id),
                    names,
                    timestamp,
                    duration,
                );
                self.active_effects.insert(key, effect);

                self.fired_alerts.extend(alerts::on_apply(def, timestamp, names, 1));
            }
        }
    }

    pub(super) fn handle_entity_death(&mut self, entity_id: i64) {
        for (key, effect) in self.active_effects.iter_mut() {
            if effect.target_entity_id != entity_id {
                continue;
            }
            if !self.definitions.def(key.def).persist_past_death {
                effect.discard();
            }
        }
    }

    pub(super) fn handle_combat_ended(&mut self) {
        self.pending_aoe_refresh = None;
        self.aoe_collecting = None;
        self.pending_dot_refresh = None;

        for (key, effect) in self.active_effects.iter_mut() {
            if !self.definitions.def(key.def).track_outside_combat {
                effect.discard();
            }
        }
    }

    pub(super) fn handle_area_change(&mut self) {
        self.pending_aoe_refresh = None;
        self.aoe_collecting = None;
        self.pending_dot_refresh = None;
        self.alacrity_buffs.clear();

        for effect in self.active_effects.values_mut() {
            effect.discard();
        }
    }
}
