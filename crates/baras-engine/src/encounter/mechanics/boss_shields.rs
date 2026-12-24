use crate::combat_log::EntityType;
use crate::context::resolve;
use crate::dsl::{ShieldDefinitionExt, Trigger, TriggerExt};
use crate::encounter::CombatEncounter;
use crate::encounter::matching::matches_source_target_filters;
use crate::encounter::matching::trigger_eval::{self, FilterContext};
use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

/// Keyed by entity name too, so shields on different entity definitions with the same slot index stay independent.
pub fn activate_shield(enc: &mut CombatEncounter, npc_log_id: i64, entity_name: &str, shield_idx: usize, total: i64) {
    enc.mechanics
        .boss_shields
        .insert((npc_log_id, entity_name.to_string(), shield_idx), (total, total));
    if let Some(npc) = enc.roster.npcs.get_mut(&npc_log_id) {
        npc.is_displayed = true;
    }
}

/// Runs after signal emission so every `GameSignal` (PhaseChanged, CounterChanged, ...) is available to start/end
/// triggers.
pub fn check_shield_triggers(signals: &[GameSignal], cache: &mut SessionCache) {
    let enc = cache.current_encounter();
    let Some(def_idx) = enc.active_boss_idx() else {
        return;
    };
    let difficulty = enc.ident.difficulty;
    let boss_def = &enc.boss_definitions()[def_idx];
    let entities = boss_def.entities.as_slice();
    if entities.iter().all(|e| e.shields.is_empty()) {
        return;
    }
    let ctx = FilterContext::of(enc, Some(cache.player.id).filter(|&id| id != 0));

    enum ShieldChange {
        Activate(i64, String, usize, i64),
        Deactivate(i64, String, usize),
        Absorb(i64, i64),
    }

    // Changes are applied after the loop, so nothing mutates mid-scan and no per-event snapshot is needed
    let mut changes: Vec<ShieldChange> = Vec::new();

    for signal in signals {
        match signal {
            // ── Damage absorption: deplete shields on the specific NPC instance ──
            GameSignal::DamageTaken {
                target_id,
                target_npc_id,
                target_entity_type,
                absorbed,
                ..
            } if *absorbed > 0 && *target_npc_id != 0 && *target_entity_type == EntityType::Npc => {
                changes.push(ShieldChange::Absorb(*target_id, *absorbed as i64));
            }

            _ => {
                for entity in entities {
                    for (shield_idx, shield) in entity.shields.iter().enumerate() {
                        // ── Start trigger: activate on the specific NPC instance ──
                        // Non-NPC signals (timer/phase/counter/combat_start) activate on every live instance of this
                        // entity.
                        if shield_signal_matches(&shield.start_trigger, signal, &ctx) {
                            let total = shield.effective_total(difficulty);
                            if let Some(log_id) = signal_npc_log_id(signal) {
                                changes.push(ShieldChange::Activate(log_id, entity.name.clone(), shield_idx, total));
                            } else {
                                // Prefer class_id against entity.ids (locale-independent); fall back to
                                // case-insensitive name for entities without ids
                                for npc in enc.roster.npcs.values().filter(|n| !n.is_dead) {
                                    let matches = if !entity.ids.is_empty() {
                                        entity.ids.contains(&npc.class_id)
                                    } else {
                                        resolve(npc.name).eq_ignore_ascii_case(&entity.name)
                                    };
                                    if matches {
                                        changes.push(ShieldChange::Activate(
                                            npc.log_id,
                                            entity.name.clone(),
                                            shield_idx,
                                            total,
                                        ));
                                    }
                                }
                            }
                        }

                        // ── End trigger: deactivate active instances of this shield ──
                        // Scoped to the matching entity definition ("Melee Add : slot 0" vs "Ranged Add : slot 0"),
                        // and to the NPC instance when the signal has one, so an effect_removed on one NPC leaves
                        // same-labeled shields on others. Non-NPC triggers deactivate all instances.
                        if shield_signal_matches(&shield.end_trigger, signal, &ctx) {
                            let sig_log_id = signal_npc_log_id(signal);
                            for (log_id, entity_name, idx) in enc.mechanics.boss_shields.keys() {
                                if *idx != shield_idx || entity_name != &entity.name {
                                    continue;
                                }
                                if let Some(sid) = sig_log_id
                                    && *log_id != sid
                                {
                                    continue;
                                }
                                changes.push(ShieldChange::Deactivate(*log_id, entity_name.clone(), *idx));
                            }
                        }
                    }
                }
            }
        }
    }

    if changes.is_empty() {
        return;
    }
    let enc = cache.current_encounter_mut();
    for change in changes {
        match change {
            ShieldChange::Activate(npc_id, entity_name, idx, total) => {
                activate_shield(enc, npc_id, &entity_name, idx, total);
            }
            ShieldChange::Deactivate(npc_id, entity_name, idx) => {
                enc.mechanics.deactivate_shield(npc_id, &entity_name, idx);
            }
            ShieldChange::Absorb(npc_id, amount) => {
                enc.mechanics.absorb_shield_damage(npc_id, amount);
            }
        }
    }
}

/// The NPC instance a signal is about, so NPCs of the same type have independent shield state. `None` for
/// phase/counter-style signals.
fn signal_npc_log_id(signal: &GameSignal) -> Option<i64> {
    match signal {
        // Effect signals: the NPC is the target
        GameSignal::EffectApplied {
            target_id,
            target_entity_type,
            ..
        }
        | GameSignal::EffectRemoved {
            target_id,
            target_entity_type,
            ..
        }
        | GameSignal::EffectChargesChanged {
            target_id,
            target_entity_type,
            ..
        } if *target_entity_type == EntityType::Npc => Some(*target_id),
        // Ability/damage/heal: the source NPC
        GameSignal::AbilityActivated {
            source_id,
            source_entity_type,
            ..
        }
        | GameSignal::DamageTaken {
            source_id,
            source_entity_type,
            ..
        }
        | GameSignal::HealingDone {
            source_id,
            source_entity_type,
            ..
        } if *source_entity_type == EntityType::Npc => Some(*source_id),
        GameSignal::NpcFirstSeen { entity_id, .. } => Some(*entity_id),
        GameSignal::EntityDeath {
            entity_id, entity_type, ..
        } if *entity_type == EntityType::Npc => Some(*entity_id),
        GameSignal::BossHpChanged { entity_id, .. } => Some(*entity_id),
        _ => None,
    }
}

/// `CombatStart` and `TimeElapsed` produce no signal here and are rejected by `validate_triggers()` at load.
fn shield_signal_matches(trigger: &Trigger, signal: &GameSignal, ctx: &FilterContext) -> bool {
    let matches = match trigger {
        Trigger::AnyOf { conditions } => return conditions.iter().any(|c| shield_signal_matches(c, signal, ctx)),

        Trigger::EffectApplied { .. } => matches!(
            signal,
            GameSignal::EffectApplied { effect_id, effect_name, .. }
                if trigger.matches_effect_applied(*effect_id as u64, Some(resolve(*effect_name)))
        ),
        Trigger::EffectRemoved { .. } => matches!(
            signal,
            GameSignal::EffectRemoved { effect_id, effect_name, .. }
                if trigger.matches_effect_removed(*effect_id as u64, Some(resolve(*effect_name)))
        ),
        Trigger::TargetSet { .. } => matches!(
            signal,
            GameSignal::TargetChanged { source_npc_id, source_name, .. }
                if trigger.matches_target_set(ctx.entities, *source_npc_id, Some(resolve(*source_name)))
        ),

        // A phase ending counts here, unlike in counters and phases
        Trigger::AnyPhaseChange => {
            return matches!(
                signal,
                GameSignal::PhaseChanged { .. } | GameSignal::PhaseEndTriggered { .. }
            );
        }
        Trigger::TimerExpires { timer_id } => {
            return matches!(signal, GameSignal::TimerExpired { timer_id: id, .. } if id == timer_id);
        }
        Trigger::TimerStarted { timer_id } => {
            return matches!(signal, GameSignal::TimerStarted { timer_id: id, .. } if id == timer_id);
        }
        Trigger::TimerCanceled { timer_id } => {
            return matches!(signal, GameSignal::TimerCanceled { timer_id: id, .. } if id == timer_id);
        }

        _ => return trigger_eval::check_signal_trigger(trigger, std::slice::from_ref(signal), ctx),
    };

    matches
        && signal.parties().is_some_and(|(mut source, mut target)| {
            source.pos = ctx.position_of(source.id);
            target.pos = ctx.position_of(target.id);
            matches_source_target_filters(trigger, ctx, source, target)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::empty_istr;

    #[test]
    fn effect_trigger_checks_the_target() {
        let trigger: Trigger =
            toml::from_str("type = \"effect_applied\"\neffects = [7]\ntarget = { selector = [100] }").unwrap();
        let enc = CombatEncounter::new(0);
        let ctx = FilterContext::of(&enc, None);
        let applied_to = |target_npc_id: i64| GameSignal::EffectApplied {
            effect_id: 7,
            effect_name: empty_istr(),
            action_id: 0,
            action_name: empty_istr(),
            source_id: 1,
            source_name: empty_istr(),
            source_entity_type: EntityType::Npc,
            source_npc_id: 300,
            target_id: 2,
            target_name: empty_istr(),
            target_entity_type: EntityType::Npc,
            target_npc_id,
            timestamp: Default::default(),
            charges: None,
        };

        assert!(shield_signal_matches(&trigger, &applied_to(100), &ctx));
        assert!(!shield_signal_matches(&trigger, &applied_to(200), &ctx));
    }
}
