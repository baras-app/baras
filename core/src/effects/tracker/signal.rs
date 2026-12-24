use super::*;

impl SignalHandler for EffectTracker {
    fn handle_signals(&mut self, signals: &[GameSignal], encounter: &crate::encounter::CombatEncounter) {
        for signal in signals {
            self.handle_signal(signal, encounter);
        }
        // Drop alacrity buffs that outlived their duration (missed removes); log time, see `effective_duration`.
        if let Some(last) = signals.last() {
            self.alacrity_buffs.prune_expired(last.timestamp());
        }
        self.evaluate_modifiers(signals);
        // Past the 10ms window only, so secondary targets arriving across batches are still collected.
        if let Some(ref collecting) = self.aoe_collecting
            && let Some(current_time) = self.clock.anchor()
        {
            let elapsed_ms = (current_time - collecting.anchor_timestamp).num_milliseconds();
            if elapsed_ms > 10 {
                self.finalize_aoe_refresh();
            }
        }
    }

    fn handle_signal(&mut self, signal: &GameSignal, encounter: &crate::encounter::CombatEncounter) {
        self.clock.advance(signal.timestamp());
        match signal {
            GameSignal::EffectApplied {
                effect_id,
                effect_name,
                action_id,
                action_name,
                source_id,
                source_name,
                source_entity_type,
                source_npc_id,
                target_id,
                target_name,
                target_entity_type,
                target_npc_id,
                timestamp,
                charges,
            } => {
                self.handle_effect_applied(
                    *effect_id,
                    *effect_name,
                    *action_id,
                    *action_name,
                    *source_id,
                    *source_name,
                    *source_entity_type,
                    *source_npc_id,
                    *target_id,
                    *target_name,
                    *target_entity_type,
                    *target_npc_id,
                    *timestamp,
                    *charges,
                    encounter,
                );
            }
            GameSignal::EffectRemoved {
                effect_id,
                effect_name,
                action_name,
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                timestamp,
                ..
            } => {
                self.handle_effect_removed(
                    *effect_id,
                    *effect_name,
                    *action_name,
                    *source_id,
                    *source_entity_type,
                    *source_name,
                    *source_npc_id,
                    *target_id,
                    *target_entity_type,
                    *target_name,
                    *target_npc_id,
                    *timestamp,
                    encounter,
                );
            }
            GameSignal::EffectChargesChanged {
                effect_id,
                effect_name,
                action_id,
                action_name,
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                timestamp,
                charges,
            } => {
                self.handle_charges_changed(
                    *effect_id,
                    *effect_name,
                    *action_id,
                    *action_name,
                    *source_id,
                    *source_entity_type,
                    *source_name,
                    *source_npc_id,
                    *target_id,
                    *target_entity_type,
                    *target_name,
                    *target_npc_id,
                    *timestamp,
                    *charges,
                    encounter,
                );
            }
            GameSignal::EntityDeath { entity_id, .. } => {
                self.handle_entity_death(*entity_id);
            }
            GameSignal::CombatEnded { .. } => {
                self.handle_combat_ended();
            }
            GameSignal::AreaEntered { area_id, .. }
                // Instanced areas fire AreaEntered twice (plain + difficulty) around the game's effect restatement;
                // only wipe on an actual area change.
                if self.last_area_id != Some(*area_id) => {
                    self.last_area_id = Some(*area_id);
                    self.handle_area_change();
                }
            GameSignal::DisciplineChanged {
                entity_id,
                discipline_id,
                ..
            } => {
                let discipline = Discipline::from_guid(*discipline_id);
                if let Some(d) = discipline {
                    self.player_disciplines.insert(*entity_id, d);
                } else {
                    self.player_disciplines.remove(entity_id);
                }
                if self.local_player_id == Some(*entity_id) {
                    self.local_player_discipline = discipline;
                }
            }
            GameSignal::AbilityActivated {
                ability_id,
                ability_name,
                source_id,
                source_name,
                source_entity_type,
                source_npc_id,
                target_id,
                target_name,
                target_entity_type,
                target_npc_id,
                timestamp,
            } => {
                let source = EntityInfo {
                    id: *source_id,
                    npc_id: *source_npc_id,
                    entity_type: *source_entity_type,
                    name: *source_name,
                };
                // The local current_targets cache may be more up to date (works outside combat) when the signal still
                // reports self-targeting. A target resolved from either cache has no known NPC class id.
                let is_self_or_empty = *target_id == 0 || *target_id == *source_id;
                let target = if !is_self_or_empty {
                    EntityInfo {
                        id: *target_id,
                        npc_id: *target_npc_id,
                        entity_type: *target_entity_type,
                        name: *target_name,
                    }
                } else if let Some((id, name, entity_type)) = self.current_targets.get(source_id).copied() {
                    EntityInfo {
                        id,
                        npc_id: 0,
                        entity_type,
                        name,
                    }
                } else if let Some(id) = encounter.roster.get_current_target(*source_id) {
                    let player = encounter.roster.players.get(&id);
                    EntityInfo {
                        id,
                        npc_id: 0,
                        entity_type: if player.is_some() {
                            EntityType::Player
                        } else {
                            EntityType::Npc
                        },
                        name: player.map(|p| p.name).unwrap_or(*source_name),
                    }
                } else {
                    source
                };

                self.handle_ability_cast(
                    *ability_id,
                    *ability_name,
                    *source_id,
                    *source_name,
                    *source_entity_type,
                    *source_npc_id,
                    target.id,
                    target.name,
                    target.entity_type,
                    target.npc_id,
                    *timestamp,
                    encounter,
                );

                self.refresh_effects_by_action(
                    *ability_id,
                    *ability_name,
                    source,
                    target,
                    *timestamp,
                    encounter,
                    RefreshTrigger::Activation,
                    false,
                );

                self.setup_pending_aoe_refresh(*ability_id, *ability_name, *source_id, *timestamp, target.id);
            }
            GameSignal::DamageTaken {
                ability_id,
                ability_name,
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                timestamp,
                defense_type_id,
                ..
            } => {
                self.handle_damage_for_aoe_refresh(*ability_id, *ability_name, *target_id, *timestamp);
                self.handle_damage_for_dot_refresh(*ability_id, *ability_name, *target_id, *timestamp);
                let is_immune_or_resist = *defense_type_id
                    == crate::game_data::defense_type::IMMUNE
                    || *defense_type_id == crate::game_data::defense_type::RESIST;
                self.refresh_effects_by_action(
                    *ability_id,
                    *ability_name,
                    EntityInfo {
                        id: *source_id,
                        npc_id: *source_npc_id,
                        entity_type: *source_entity_type,
                        name: *source_name,
                    },
                    EntityInfo {
                        id: *target_id,
                        npc_id: *target_npc_id,
                        entity_type: *target_entity_type,
                        name: *target_name,
                    },
                    *timestamp,
                    encounter,
                    RefreshTrigger::Damage,
                    is_immune_or_resist,
                );
                self.handle_ability_event_trigger(
                    *ability_id,
                    *ability_name,
                    *source_id,
                    *source_name,
                    *source_entity_type,
                    *source_npc_id,
                    *target_id,
                    *target_name,
                    *target_entity_type,
                    *target_npc_id,
                    *timestamp,
                    encounter,
                    |def| {
                        def.is_damage_taken_trigger()
                            && def.trigger.matches_damage_taken(
                                *ability_id as u64,
                                Some(crate::context::resolve(*ability_name)),
                                *defense_type_id,
                            )
                    },
                );
            }
            GameSignal::HealingDone {
                ability_id,
                ability_name,
                source_id,
                source_entity_type,
                source_name,
                source_npc_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                timestamp,
                ..
            } => {
                self.refresh_effects_by_action(
                    *ability_id,
                    *ability_name,
                    EntityInfo {
                        id: *source_id,
                        npc_id: *source_npc_id,
                        entity_type: *source_entity_type,
                        name: *source_name,
                    },
                    EntityInfo {
                        id: *target_id,
                        npc_id: *target_npc_id,
                        entity_type: *target_entity_type,
                        name: *target_name,
                    },
                    *timestamp,
                    encounter,
                    RefreshTrigger::Heal,
                    false,
                );
                self.handle_ability_event_trigger(
                    *ability_id,
                    *ability_name,
                    *source_id,
                    *source_name,
                    *source_entity_type,
                    *source_npc_id,
                    *target_id,
                    *target_name,
                    *target_entity_type,
                    *target_npc_id,
                    *timestamp,
                    encounter,
                    EffectDefinition::is_healing_taken_trigger,
                );
            }
            GameSignal::TargetChanged {
                source_id,
                target_id,
                target_entity_type,
                target_name,
                ..
            } => {
                self.current_targets
                    .insert(*source_id, (*target_id, *target_name, *target_entity_type));
            }
            GameSignal::TargetCleared { source_id, .. } => {
                self.current_targets.remove(source_id);
            }
            _ => {}
        }
    }
}
