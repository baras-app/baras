use crate::combat_log::EntityType;
use crate::context::resolve;
use crate::dsl::ShieldDefinitionExt;
use crate::dsl::triggers::EntitySelectorExt;
use crate::encounter::CombatEncounter;
use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

/// Activate a boss shield with its difficulty-resolved HP value.
/// Keyed by (log_id, entity_name, shield_idx) so that shields on different entity
/// definitions with the same slot index remain independent.
pub fn activate_shield(enc: &mut CombatEncounter, npc_log_id: i64, entity_name: &str, shield_idx: usize, total: i64) {
    enc.mechanics
        .boss_shields
        .insert((npc_log_id, entity_name.to_string(), shield_idx), (total, total));
    if let Some(npc) = enc.roster.npcs.get_mut(&npc_log_id) {
        npc.is_displayed = true;
    }
}

/// Evaluate shield start/end triggers against the emitted signal vec and update
/// boss shield state (activate, deactivate, deplete).
///
/// This runs after Phase 2 signal emission so that all `GameSignal` variants —
/// including `PhaseChanged`, `CounterChanged`, `TimerExpires`, etc. — are
/// available for `start_trigger` / `end_trigger` matching.
pub fn check_shield_triggers(signals: &[GameSignal], cache: &mut SessionCache) {
    let Some(enc) = cache.current_encounter() else {
        return;
    };
    let Some(def_idx) = enc.active_boss_idx() else {
        return;
    };
    let difficulty = enc.ident.difficulty;
    let boss_def = &enc.boss_definitions()[def_idx];
    let entities = boss_def.entities.as_slice();

    // Collect all shield state changes before mutating.
    // Each item is either:
    //   ShieldChange::Activate(npc_log_id, entity_name, shield_idx, effective_total)
    //   ShieldChange::Deactivate(npc_log_id, entity_name, shield_idx)
    //   ShieldChange::Absorb(npc_log_id, amount)
    enum ShieldChange {
        Activate(i64, String, usize, i64),
        Deactivate(i64, String, usize),
        Absorb(i64, i64),
    }

    // Shield keys and live NPCs are read straight from the encounter: changes
    // are collected here and applied after the loop, so nothing mutates
    // mid-scan and no per-event snapshot is needed.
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
                        // For NPC-scoped signals (effect/damage/etc.), activate on
                        // that exact instance. For non-NPC signals (timer/phase/
                        // counter/combat_start), activate on every live NPC instance
                        // matching this entity definition.
                        if shield_signal_matches(&shield.start_trigger, signal, entities) {
                            let total = shield.effective_total(difficulty);
                            if let Some(log_id) = signal_npc_log_id(signal) {
                                changes.push(ShieldChange::Activate(log_id, entity.name.clone(), shield_idx, total));
                            } else {
                                // Non-NPC signals (timer/phase/counter/combat_start)
                                // activate on every matching live instance.
                                // Roster-based match: prefer class_id lookup
                                // against entity.ids (locale-independent, IDs are
                                // the same across DE/FR/EN clients). Fall back to
                                // case-insensitive name match for entities
                                // without configured ids.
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
                        // Scoped to the entity definition whose end_trigger matched,
                        // so "Melee Add : slot 0" and "Ranged Add : slot 0" are independent
                        // and one firing its end trigger does not deactivate the other.
                        // When the signal is tied to a specific NPC instance
                        // (effect/damage/etc.), further scope to that log_id so an
                        // effect_removed on one NPC does not deactivate same-labeled
                        // shields on other NPCs that share the trigger's effect id.
                        // Phase/counter/non-NPC triggers have no log_id and still
                        // deactivate all instances of the matching entity's shields.
                        if shield_signal_matches(&shield.end_trigger, signal, entities) {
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

    // Apply all collected changes
    if changes.is_empty() {
        return;
    }
    let Some(enc) = cache.current_encounter_mut() else {
        return;
    };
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

/// Extract the NPC instance log_id from a signal — the specific NPC this signal is "about".
///
/// Used by the shield system to key activation/deactivation against the correct NPC instance
/// rather than the class/template ID, so multiple NPCs of the same type have independent state.
///
/// Returns `None` for signals that aren't tied to a specific NPC instance (e.g. phase/counter changes).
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
        // Ability/damage/heal: source NPC (the one casting/dealing)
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
        // NPC lifecycle
        GameSignal::NpcFirstSeen { entity_id, .. } => Some(*entity_id),
        GameSignal::EntityDeath {
            entity_id, entity_type, ..
        } if *entity_type == EntityType::Npc => Some(*entity_id),
        // BossHpChanged: the boss NPC
        GameSignal::BossHpChanged { entity_id, .. } => Some(*entity_id),
        // Phase/counter/timer/combat signals are not instance-specific
        _ => None,
    }
}

/// Check whether a shield `Trigger` matches a given `GameSignal`.
///
/// This is the shield-specific counterpart to the timer signal dispatch in
/// `timers/signal_handlers.rs`. It evaluates the full `Trigger` enum against
/// the emitted signal vec, making all signal-producing variants available.
///
/// `CombatStart` and `TimeElapsed` are intentionally excluded — they produce no
/// signal and are caught by `validate_triggers()` at config load time.
fn shield_signal_matches(
    trigger: &crate::dsl::Trigger,
    signal: &GameSignal,
    entities: &[crate::dsl::EntityDefinition],
) -> bool {
    use crate::context::resolve;
    use crate::dsl::Trigger;

    match trigger {
        Trigger::AnyOf { conditions } => conditions.iter().any(|c| shield_signal_matches(c, signal, entities)),

        Trigger::EffectApplied { effects, .. } => {
            if let GameSignal::EffectApplied {
                effect_id, effect_name, ..
            } = signal
            {
                let name = resolve(*effect_name);
                !effects.is_empty() && effects.iter().any(|s| s.matches(*effect_id as u64, Some(name)))
            } else {
                false
            }
        }

        Trigger::EffectRemoved { effects, .. } => {
            if let GameSignal::EffectRemoved {
                effect_id, effect_name, ..
            } = signal
            {
                let name = resolve(*effect_name);
                !effects.is_empty() && effects.iter().any(|s| s.matches(*effect_id as u64, Some(name)))
            } else {
                false
            }
        }

        Trigger::AbilityCast { abilities, .. } => {
            if let GameSignal::AbilityActivated {
                ability_id,
                ability_name,
                ..
            } = signal
            {
                let name = resolve(*ability_name);
                !abilities.is_empty() && abilities.iter().any(|s| s.matches(*ability_id as u64, Some(name)))
            } else {
                false
            }
        }

        Trigger::DamageTaken { .. } | Trigger::DamageDealt { .. } => {
            if let GameSignal::DamageTaken {
                ability_id,
                ability_name,
                defense_type_id,
                ..
            } = signal
            {
                let name = resolve(*ability_name);
                trigger.matches_damage_taken(*ability_id as u64, Some(name), *defense_type_id)
            } else {
                false
            }
        }

        Trigger::HealingTaken { abilities, .. } => {
            if let GameSignal::HealingDone {
                ability_id,
                ability_name,
                ..
            } = signal
            {
                let name = resolve(*ability_name);
                !abilities.is_empty() && abilities.iter().any(|s| s.matches(*ability_id as u64, Some(name)))
            } else {
                false
            }
        }

        Trigger::ThreatModified { .. } => {
            if let GameSignal::ThreatModified {
                ability_id,
                ability_name,
                threat,
                ..
            } = signal
            {
                let name = resolve(*ability_name);
                trigger.matches_threat_modified(*ability_id as u64, Some(name), *threat)
            } else {
                false
            }
        }

        Trigger::NpcAppears { selector, .. } => {
            if let GameSignal::NpcFirstSeen {
                npc_id, entity_name, ..
            } = signal
            {
                !selector.is_empty() && selector.matches_with_roster(entities, *npc_id, Some(entity_name.as_str()))
            } else {
                false
            }
        }

        Trigger::EntityDeath { selector, .. } => {
            if let GameSignal::EntityDeath {
                npc_id, entity_name, ..
            } = signal
            {
                if selector.is_empty() {
                    return true;
                }
                selector.matches_with_roster(entities, *npc_id, Some(entity_name.as_str()))
            } else {
                false
            }
        }

        Trigger::BossHpBelow { hp_percent, selector } => {
            if let GameSignal::BossHpChanged {
                npc_id,
                entity_name,
                old_hp_percent,
                new_hp_percent,
                ..
            } = signal
            {
                let crossed = *old_hp_percent > *hp_percent && *new_hp_percent <= *hp_percent + 0.01;
                if !crossed {
                    return false;
                }
                if selector.is_empty() {
                    return true;
                }
                selector.matches_with_roster(entities, *npc_id, Some(entity_name.as_str()))
            } else {
                false
            }
        }

        Trigger::BossHpAbove { hp_percent, selector } => {
            if let GameSignal::BossHpChanged {
                npc_id,
                entity_name,
                old_hp_percent,
                new_hp_percent,
                ..
            } = signal
            {
                let crossed = *old_hp_percent < *hp_percent && *new_hp_percent >= *hp_percent - 0.01;
                if !crossed {
                    return false;
                }
                if selector.is_empty() {
                    return true;
                }
                selector.matches_with_roster(entities, *npc_id, Some(entity_name.as_str()))
            } else {
                false
            }
        }

        Trigger::PhaseEntered { phase_id } => {
            matches!(signal, GameSignal::PhaseChanged { new_phase, .. } if new_phase == phase_id)
        }

        Trigger::PhaseEnded { phase_id } => {
            matches!(signal, GameSignal::PhaseEndTriggered { phase_id: pid, .. } if pid == phase_id)
        }

        Trigger::AnyPhaseChange => {
            matches!(
                signal,
                GameSignal::PhaseChanged { .. } | GameSignal::PhaseEndTriggered { .. }
            )
        }

        Trigger::CounterReaches { counter_id, value } => {
            matches!(
                signal,
                GameSignal::CounterChanged { counter_id: cid, old_value, new_value, .. }
                    if cid == counter_id && new_value == value && old_value != value
            )
        }

        Trigger::CounterChanges { counter_id } => {
            matches!(signal, GameSignal::CounterChanged { counter_id: cid, .. } if cid == counter_id)
        }

        Trigger::TimerExpires { timer_id } => {
            matches!(signal, GameSignal::TimerExpired { timer_id: tid, .. } if tid == timer_id)
        }

        Trigger::TimerStarted { timer_id } => {
            matches!(signal, GameSignal::TimerStarted { timer_id: tid, .. } if tid == timer_id)
        }

        Trigger::TimerCanceled { timer_id } => {
            matches!(signal, GameSignal::TimerCanceled { timer_id: tid, .. } if tid == timer_id)
        }

        Trigger::TargetSet { selector, .. } => {
            if let GameSignal::TargetChanged {
                source_npc_id,
                source_name,
                ..
            } = signal
            {
                if selector.is_empty() {
                    return false;
                }
                let name = resolve(*source_name);
                selector.matches_with_roster(entities, *source_npc_id, Some(name))
            } else {
                false
            }
        }

        Trigger::CombatStart | Trigger::TimeElapsed { .. } => false,
        Trigger::CombatEnd => matches!(signal, GameSignal::CombatEnded { .. }),
        Trigger::Manual | Trigger::Never => false,
        Trigger::ChargesChanged { .. }
        | Trigger::SelfChargesChanged { .. }
        | Trigger::ResourceSpent { .. }
        | Trigger::HealingDealt { .. }
        | Trigger::KillingBlow => false,
    }
}
