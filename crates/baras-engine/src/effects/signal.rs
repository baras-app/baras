use super::{EffectDefinition, EffectTracker, RefreshTrigger};
use crate::fight::Fight;
use crate::game_data::Discipline;
use crate::game_time::GameTime;
use crate::log::EntityKind;
use crate::signal::{Party, Signal};

impl EffectTracker {
    pub fn handle_signals(
        &mut self,
        signals: &[Signal],
        encounter: &Fight,
        local_player_id: Option<i64>,
        now: GameTime,
    ) {
        self.local_player_id = local_player_id;
        for signal in signals {
            self.on_signal(signal, encounter);
        }
        // Drop alacrity buffs that outlived their duration (missed removes); log time, see `effective_duration`.
        if let Some(last) = signals.last() {
            self.alacrity_buffs.prune_expired(last.timestamp());
        }
        self.evaluate_modifiers(signals);
        // Past the 10ms window only, so secondary targets arriving across batches are still collected.
        if let Some(ref collecting) = self.aoe_collecting
            && (now - collecting.anchor_timestamp).num_milliseconds() > 10
        {
            self.finalize_aoe_refresh();
        }
    }

    pub(super) fn on_signal(&mut self, signal: &Signal, encounter: &Fight) {
        match signal {
            Signal::EffectApplied {
                effect_id,
                effect_name,
                ability_id,
                ability_name,
                source,
                target,
                timestamp,
                charges,
            } => {
                self.handle_effect_applied(
                    *effect_id,
                    *effect_name,
                    *ability_id,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    *charges,
                    encounter,
                );
            }
            Signal::EffectRemoved {
                effect_id,
                effect_name,
                ability_name,
                source,
                target,
                timestamp,
                ..
            } => {
                self.handle_effect_removed(
                    *effect_id,
                    *effect_name,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    encounter,
                );
            }
            Signal::EffectChargesChanged {
                effect_id,
                effect_name,
                ability_name,
                source,
                target,
                timestamp,
                charges,
                ..
            } => {
                self.handle_charges_changed(
                    *effect_id,
                    *effect_name,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    *charges,
                    encounter,
                );
            }
            Signal::EntityDeath { entity, .. } => {
                self.handle_entity_death(entity.id);
            }
            Signal::CombatEnded { .. } => {
                self.handle_combat_ended();
            }
            Signal::AreaEntered { area_id, .. }
                // Instanced areas fire AreaEntered twice (plain + difficulty) around the game's effect restatement;
                // only wipe on an actual area change.
                if self.last_area_id != Some(*area_id) => {
                    self.last_area_id = Some(*area_id);
                    self.handle_area_change();
                }
            Signal::DisciplineChanged {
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
            Signal::AbilityActivated {
                ability_id,
                ability_name,
                source,
                target,
                timestamp,
            } => {
                let target = self.cast_target(*source, *target, encounter);
                self.handle_ability_cast(*ability_id, *ability_name, *source, target, *timestamp, encounter);

                self.refresh_effects_by_action(
                    *ability_id,
                    *ability_name,
                    *source,
                    target,
                    *timestamp,
                    encounter,
                    RefreshTrigger::Activation,
                    false,
                );

                self.setup_pending_aoe_refresh(*ability_id, *ability_name, source.id, *timestamp, target.id);
            }
            Signal::DamageTaken {
                ability_id,
                ability_name,
                source,
                target,
                timestamp,
                defense_type_id,
                ..
            } => {
                self.handle_damage_for_aoe_refresh(*ability_id, *ability_name, target.id, *timestamp);
                self.handle_damage_for_dot_refresh(*ability_id, *ability_name, target.id, *timestamp);
                let is_immune_or_resist = *defense_type_id
                    == crate::game_data::defense_type::IMMUNE
                    || *defense_type_id == crate::game_data::defense_type::RESIST;
                self.refresh_effects_by_action(
                    *ability_id,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    encounter,
                    RefreshTrigger::Damage,
                    is_immune_or_resist,
                );
                self.handle_ability_event_trigger(
                    *ability_id,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    encounter,
                    |def| {
                        def.is_damage_taken_trigger()
                            && def.trigger.matches_damage_taken(
                                *ability_id as u64,
                                Some(ability_name.as_str()),
                                *defense_type_id,
                            )
                    },
                );
            }
            Signal::HealingDone {
                ability_id,
                ability_name,
                source,
                target,
                timestamp,
                ..
            } => {
                self.refresh_effects_by_action(
                    *ability_id,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    encounter,
                    RefreshTrigger::Heal,
                    false,
                );
                self.handle_ability_event_trigger(
                    *ability_id,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    encounter,
                    EffectDefinition::is_healing_taken_trigger,
                );
            }
            Signal::TargetChanged { source, target, .. } => {
                self.current_targets.insert(source.id, *target);
            }
            Signal::TargetCleared { source_id, .. } => {
                self.current_targets.remove(source_id);
            }
            _ => {}
        }
    }

    /// `current_targets` may be more up to date than the engine's (works outside combat) when the signal still reports
    /// the caster as target. A target found this way counts as one without an NPC class id.
    fn cast_target(&self, source: Party, target: Party, encounter: &Fight) -> Party {
        if target.id != 0 && target.id != source.id {
            return target;
        }
        if let Some(current) = self.current_targets.get(&source.id) {
            return Party { npc_id: 0, ..*current };
        }
        let Some(id) = encounter.roster.get_current_target(source.id) else {
            return source;
        };
        let player = encounter.roster.players.get(&id);
        Party {
            id,
            npc_id: 0,
            kind: match player {
                Some(_) => EntityKind::Player,
                None => EntityKind::Npc,
            },
            name: player.map_or(source.name, |player| player.name),
        }
    }
}
