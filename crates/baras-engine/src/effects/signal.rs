use super::{EffectTracker, RefreshTrigger};
use crate::fight::Fight;
use crate::game_time::GameTime;
use crate::signal::Signal;

impl EffectTracker {
    pub fn handle_signals(
        &mut self,
        signals: &[Signal],
        encounter: &Fight,
        local_player_id: Option<i64>,
        now: GameTime,
    ) {
        self.players.local_id = local_player_id;
        self.players.is_pvp = encounter.is_pvp();
        self.players.content = encounter.ident.content();
        self.players.game_effects.begin_batch();
        for signal in signals {
            self.on_signal(signal, encounter);
        }
        // Drop alacrity buffs that outlived their duration (missed removes); log time, see `effective_duration`.
        if let Some(last) = signals.last() {
            self.timing.buffs.prune_expired(last.timestamp());
        }
        self.follow_states(encounter);
        self.evaluate_modifiers(signals, encounter);
        // Past the 10ms window only, so secondary targets arriving across batches are still collected.
        if let Some(ref collecting) = self.pending.collecting
            && (now - collecting.anchor_timestamp).num_milliseconds() > 10
        {
            self.finalize_aoe_refresh();
        }
    }

    pub(super) fn on_signal(&mut self, signal: &Signal, encounter: &Fight) {
        self.note_game_effects(signal);
        match signal {
            Signal::EffectApplied {
                effect_id,
                effect_name,
                ability_id,
                ability_name,
                source,
                target,
                timestamp,
                stacks,
            } => {
                self.handle_effect_applied(
                    *effect_id,
                    *effect_name,
                    *ability_id,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    *stacks,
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
                self.handle_effect_removed(*effect_id, *effect_name, *source, *target, *timestamp);
                self.start_on_removal(
                    *effect_id,
                    *effect_name,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    encounter,
                );
            }
            Signal::EffectStacksChanged {
                effect_id,
                effect_name,
                ability_name,
                source,
                target,
                timestamp,
                stacks,
                ..
            } => {
                self.handle_stacks_changed(
                    *effect_id,
                    *effect_name,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    *stacks,
                    encounter,
                );
                self.start_on_stacks(
                    *effect_id,
                    *effect_name,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    *stacks,
                    encounter,
                );
            }
            Signal::EntityDeath { entity, .. } => {
                self.handle_entity_death(entity.id);
            }
            Signal::CombatEnded { .. } => {
                self.handle_combat_ended();
            }
            Signal::AreaEntered { area_id, timestamp, .. }
                // Instanced areas fire AreaEntered twice (plain + difficulty) around the game's effect restatement;
                // only wipe on an actual area change.
                if self.last_area_id != Some(*area_id) => {
                    self.last_area_id = Some(*area_id);
                    self.handle_area_change(*timestamp);
                }
            Signal::DisciplineChanged {
                entity_id,
                discipline_id,
                ..
            } => {
                self.players.set_discipline(*entity_id, *discipline_id);
            }
            Signal::AbilityActivated {
                ability_id,
                ability_name,
                source,
                target,
                timestamp,
            } => {
                let target = self.players.cast_target(*source, *target, encounter);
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
                self.handle_hit(
                    *ability_id,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    encounter,
                    |trigger| {
                        trigger.matches_damage_taken(*ability_id as u64, Some(ability_name.as_str()), *defense_type_id)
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
                self.handle_hit(
                    *ability_id,
                    *ability_name,
                    *source,
                    *target,
                    *timestamp,
                    encounter,
                    |trigger| trigger.matches_healing_taken(*ability_id as u64, Some(ability_name.as_str())),
                );
            }
            Signal::TargetChanged { source, target, .. } => {
                self.players.targets.insert(source.id, *target);
            }
            Signal::TargetCleared { source_id, .. } => {
                self.players.targets.remove(source_id);
            }
            _ => {}
        }
    }
}
