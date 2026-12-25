use super::*;

impl EffectTracker {
    pub(super) fn handle_ability_cast(
        &mut self,
        ability_id: i64,
        ability_name: IStr,
        source: Party,
        target: Party,
        timestamp: NaiveDateTime,
        encounter: &CombatEncounter,
    ) {
        let ability_name_str = crate::intern::resolve(ability_name);

        let matching_defs: Vec<_> = self
            .definitions
            .find_ability_cast_matching(ability_id as u64, Some(ability_name_str));

        if matching_defs.is_empty() {
            return;
        }

        let ctx = self.filter_ctx(encounter);
        let names = LogNames {
            source: source.name,
            target: target.name,
            ability: ability_name,
            effect: ability_name,
        };
        for (def_id, def) in matching_defs {
            // The index also contains DamageTaken/HealingTaken
            if !def.is_ability_cast_trigger() {
                continue;
            }

            if !self.matches_filters(&ctx, def, source, target) {
                continue;
            }

            if def.is_alert {
                self.cues.push(alerts::instant(def, timestamp, names, 1));
                continue;
            }

            // Per-target overlays (raid frames, DoT tracker, boss HP) hold the effect on the entity the
            // cast landed on; a friendly cast with a non-player targeted lands on the caster.
            // Procs and cooldowns stay on the caster.
            let on_raid_frames = def.display_targets.contains(&DisplayTarget::RaidFrames);
            let on_target = if on_raid_frames {
                target.entity_type == EntityType::Player
            } else {
                def.display_targets.contains(&DisplayTarget::DotTracker)
                    || def.display_targets.contains(&DisplayTarget::BossHealth)
            };
            let (holder_id, holder_name) = if on_target {
                (target.id, target.name)
            } else {
                (source.id, if on_raid_frames { source.name } else { target.name })
            };
            let cast_target_id = (!on_target && !on_raid_frames).then_some(target.id);
            let names = LogNames {
                target: holder_name,
                ..names
            };
            let key = EffectKey::for_scope(def_id, def.refresh_scope, source.id, holder_id);

            let duration = self.effective_duration(def, timestamp);

            if let Some(existing) = self.active_effects.get_mut(&key) {
                // Only while in base duration: in the ready state a trigger is a fresh activation.
                if def.ignore_refreshes && existing.is_in_base_duration(timestamp) {
                    continue;
                }

                existing.refresh(timestamp, duration);

                // Recast on a different target: a source-scoped effect moves with it
                if existing.target_name != holder_name {
                    existing.target_entity_id = holder_id;
                    existing.target_name = holder_name;
                    existing.set_display_template(def.display_text());
                }
                existing.cast_target_id = cast_target_id;

                self.cues.extend(alerts::on_apply(def, timestamp, names, 1));
            } else {
                // Caster-held effects keep the cast target as their displayed name
                let mut effect = ActiveEffect::from_definition(
                    def,
                    ability_id as u64,
                    (source.id, holder_id),
                    names,
                    timestamp,
                    duration,
                );
                effect.cast_target_id = cast_target_id;
                self.active_effects.insert(key, effect);

                self.cues.extend(alerts::on_apply(def, timestamp, names, 1));
            }

            // Same raid-frame registration rule as a logged application
            if on_raid_frames && self.local_player_id == Some(source.id) {
                self.new_targets.push(NewTargetInfo {
                    entity_id: holder_id,
                    name: holder_name,
                });
            }
        }
    }

    /// No refresh or charge logic: (re)starts the timer on each event.
    pub(super) fn handle_ability_event_trigger(
        &mut self,
        ability_id: i64,
        ability_name: IStr,
        source: Party,
        target: Party,
        timestamp: NaiveDateTime,
        encounter: &CombatEncounter,
        trigger_check: impl Fn(&EffectDefinition) -> bool,
    ) {
        let ability_name_str = crate::intern::resolve(ability_name);

        let matching_defs: Vec<_> = self
            .definitions
            .find_ability_cast_matching(ability_id as u64, Some(ability_name_str));

        if matching_defs.is_empty() {
            return;
        }

        let ctx = self.filter_ctx(encounter);

        let names = LogNames {
            source: source.name,
            target: target.name,
            ability: ability_name,
            effect: ability_name,
        };
        for (def_id, def) in matching_defs {
            if !trigger_check(def) {
                continue;
            }
            if !self.matches_filters(&ctx, def, source, target) {
                continue;
            }

            if def.is_alert {
                self.cues.push(alerts::instant(def, timestamp, names, 1));
                continue;
            }

            let key = EffectKey::for_scope(def_id, def.refresh_scope, source.id, target.id);
            let duration = self.effective_duration(def, timestamp);

            if let Some(existing) = self.active_effects.get_mut(&key) {
                // Only while in base duration: in the ready state a trigger is a fresh activation.
                if def.ignore_refreshes && existing.is_in_base_duration(timestamp) {
                    continue;
                }

                existing.refresh(timestamp, duration);

                self.cues.extend(alerts::on_apply(def, timestamp, names, 1));
            } else {
                let effect = ActiveEffect::from_definition(
                    def,
                    ability_id as u64,
                    (source.id, target.id),
                    names,
                    timestamp,
                    duration,
                );
                self.active_effects.insert(key, effect);

                self.cues.extend(alerts::on_apply(def, timestamp, names, 1));
            }
        }
    }
}
