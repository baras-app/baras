use crate::combat_log::{CombatEvent, EntityType};
use crate::context::resolve;
use crate::dsl::triggers::EntitySelectorExt;
use crate::dsl::{BossEncounterDefinitionExt, ShieldDefinitionExt};
use crate::encounter::combat::ActiveBoss;
use crate::encounter::{EncounterState, PlayerGear};
use crate::game_data::{
    BATTLE_REZ_ABILITY_IDS, Difficulty, Discipline, SCRIPTED_REVIVE_EFFECT_IDS, correct_apply_charges, defense_type,
    effect_id, effect_type_id, narrow_disciplines, resolved_discipline,
};
use crate::signal_processor::signal::GameSignal;
use crate::state::cache::SessionCache;

use super::{challenge, combat_state, counter, phase};

/// Processes combat events, routes them to encounters, and emits signals.
/// This is the state machine that manages combat lifecycle.
pub struct EventProcessor;

impl Default for EventProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl EventProcessor {
    pub fn new() -> Self {
        Self
    }

    /// Process an incoming event.
    /// Updates the cache and returns signals for cross-cutting concerns.
    /// Returns the event back along with signals to avoid cloning.
    /// The bool indicates whether the event was accumulated (for parquet filtering).
    pub fn process_event(
        &mut self,
        event: CombatEvent,
        cache: &mut SessionCache,
    ) -> (Vec<GameSignal>, CombatEvent, bool) {
        let mut signals = Vec::with_capacity(8);

        // ═══════════════════════════════════════════════════════════════════════
        // PHASE 1: Global Event Handlers (state-independent)
        // ═══════════════════════════════════════════════════════════════════════

        // 1a. Shield attribution (read by challenges, metrics and the parquet writer)
        track_shields(&event, cache);

        // 1a'. Last-known entity positions (read by position-constrained triggers;
        // must run first so all downstream evaluation sees this event's coordinates)
        if let Some(enc) = cache.current_encounter_mut() {
            enc.update_entity_positions(&event);
        }
        self.check_operation_timer_start(&event, cache, &mut signals);

        // AreaEntered and EnterCombat are emitted for the local player. Remember
        // that identity before the entity-ID-sorted discipline batch arrives.
        self.observe_local_player_identity(&event, cache);

        // 1a. Player/discipline tracking
        // Deferred inferred-discipline eviction after an area change: wait until
        // the prior encounter is finalized (state NotStarted) so its summary
        // snapshots disciplines first — warzones often finalize via combat
        // timeout well after the zone-out AreaEntered.
        if cache.inferred_discipline_eviction_pending
            && cache
                .current_encounter()
                .is_none_or(|e| e.state == EncounterState::NotStarted)
        {
            cache.evict_inferred_disciplines();
        }
        self.handle_discipline_event(&event, cache, &mut signals);
        self.record_player_gear(&event, cache);
        self.detect_discipline_from_ability(&event, cache, &mut signals);
        self.update_registered_player_health(&event, cache);

        // 1b. Entity lifecycle (death/revive)
        self.handle_entity_lifecycle(&event, cache, &mut signals);

        // 1b'. Synthetic death from 0 HP observation (handles missing death events
        // in 16-man and other content where SWTOR doesn't log entity death events)
        self.handle_zero_hp_deaths(&event, cache, &mut signals);

        // 1c. Area transitions
        track_pvp_medals(&event, cache);
        self.handle_area_transition(&event, cache, &mut signals);

        // Detect missing area: if no AreaEntered has been seen after the first event,
        // the log file is incomplete (e.g., crash/disconnect caused SWTOR to resume
        // logging without emitting an initial AreaEntered).
        if !cache.missing_area && cache.current_area.area_id == 0 && event.effect.type_id != effect_type_id::AREAENTERED
        {
            cache.missing_area = true;
        }

        // 1d. NPC first seen tracking (for ANY NPC, not just bosses)
        self.handle_npc_first_seen(&event, cache, &mut signals);

        // 1e. Boss encounter detection
        self.handle_boss_detection(&event, cache, &mut signals);

        // 1f. Boss HP tracking and phase transitions
        self.handle_boss_hp_and_phases(&event, cache, &mut signals);

        // 1g. NPC Target Tracking
        self.handle_target_changed(&event, cache, &mut signals);

        // 1h. Battle rez tracking (must run after target tracking and entity lifecycle)
        self.handle_battle_rez_tracking(&event, cache);

        // Refresh per-event evaluation caches now that the entity roster and
        // active boss for this event are finalized. The phase/counter trigger
        // evaluation below reads these; they rebuild only when the NPC roster
        // grows or the active boss/difficulty changes.
        if let Some(enc) = cache.current_encounter_mut() {
            enc.refresh_eval_caches();
        }

        // ═══════════════════════════════════════════════════════════════════════
        // PHASE 2: Signal Emission (pure transformation)
        // ═══════════════════════════════════════════════════════════════════════

        self.emit_effect_signals(&event, &mut signals);
        self.emit_action_signals(&event, cache, &mut signals);
        self.emit_damage_signals(&event, &mut signals);
        self.emit_healing_signals(&event, &mut signals);
        self.emit_threat_signals(&event, &mut signals);

        // Effect stack counters: update per-entity stack state and aggregate
        // Must run after effect signals are emitted, before the counter↔phase loop.
        signals.extend(counter::check_effect_stack_counters(cache, &signals, event.timestamp));

        // Check if current phase's end_trigger fired (emits PhaseEndTriggered signal)
        signals.extend(phase::check_phase_end_triggers(&event, cache, &signals));

        // ── Counter ↔ Phase fixed-point loop ────────────────────────────────
        //
        // Counters and phases can trigger each other:
        //   - Counter increments can satisfy counter_conditions on phases
        //   - Phase transitions produce PhaseChanged/PhaseEndTriggered signals
        //     that counters react to (PhaseEntered, PhaseEnded, AnyPhaseChange)
        //   - Counter changes produce CounterChanged signals that other counters
        //     or phases may react to (CounterReaches)
        //
        // We evaluate in a loop until no new signals are produced (fixed-point).
        // The watermark tracks which signals have already been processed so each
        // iteration only evaluates NEW signals — preventing double-counting.
        //
        // First iteration: evaluate counters against the raw event + all signals
        // so far (event-based triggers like AbilityCast only fire here).
        // Subsequent iterations: evaluate counters against new signals only.
        //
        // Phases are naturally idempotent (current_phase == target is skipped).
        // Counters are safe because each iteration only sees new signals via watermark.
        //
        // Termination: bounded by number of phases (each can enter at most once)
        // plus number of counters. Safety cap prevents infinite loops from
        // circular definitions.

        const MAX_ITERATIONS: usize = 20;
        let skip_time_phases = cache.is_in_grace_window();

        // First iteration: event-based counter evaluation
        let mut counter_seen = signals.len();
        signals.extend(counter::check_counter_increments(&event, cache, &signals));

        for iteration in 0..MAX_ITERATIONS {
            let watermark = signals.len();

            // Phases: check all transition types against current signal state
            signals.extend(phase::check_ability_phase_transitions(&event, cache, &signals));
            signals.extend(phase::check_entity_phase_transitions(cache, &signals, event.timestamp));
            if !skip_time_phases {
                signals.extend(phase::check_time_phase_transitions(cache, event.timestamp));
            }

            // Check if current phase's end_trigger fired from new signals
            signals.extend(phase::check_phase_end_triggers(&event, cache, &signals));

            // Evaluate counters against the signals they have not seen yet, including
            // counter changes from the event-based pass above
            let new_counter_signals =
                counter::check_counter_signal_triggers(cache, &signals[counter_seen..], event.timestamp);
            counter_seen = signals.len();
            signals.extend(new_counter_signals);

            // If still nothing new after counter eval, we're done
            if signals.len() == watermark {
                break;
            }

            if iteration == MAX_ITERATIONS - 1 {
                tracing::warn!(
                    "Counter/phase fixed-point loop hit safety cap ({MAX_ITERATIONS} iterations). \
                     Possible circular trigger definition."
                );
            }
        }

        // Boss shield activation/deactivation/depletion.
        // Runs after the full fixed-point loop so phase/counter signals are visible.
        self.check_shield_triggers(&signals, cache);

        // Victory trigger detection (for special encounters like Coratanni)
        // Must happen after signals are emitted to support HP-based victory triggers
        self.handle_victory_trigger(&event, &signals, cache);

        // Process challenge metrics (accumulates values, polled with combat data)
        // Grace-window events reach the tracker too; it keeps only trailing hits on the dead boss
        challenge::process_challenge_events(&event, cache);

        // ═══════════════════════════════════════════════════════════════════════
        // PHASE 3: Combat State Machine
        // ═══════════════════════════════════════════════════════════════════════

        let (combat_signals, was_accumulated) = combat_state::advance_combat_state(&event, cache);
        signals.extend(combat_signals);
        if was_accumulated && !cache.shields.credits().is_empty() {
            let credits = cache.shields.credits().to_vec();
            if let Some(enc) = cache.current_encounter_mut() {
                enc.credit_shielding(&credits);
            }
        }

        (signals, event, was_accumulated)
    }

    fn update_primary_player(&self, event: &CombatEvent, cache: &mut SessionCache) {
        if !cache.player_initialized {
            cache.player.name = event.source_entity.name;
            cache.player.id = event.source_entity.log_id;
            cache.player_initialized = true;
        }
        cache.player.class_name = resolve(event.effect.effect_name).to_string();
        cache.player.class_id = event.effect.effect_id;
        cache.player.discipline_id = event.effect.discipline_id;
        cache.player.discipline_name = resolve(event.effect.discipline_name).to_string();
    }

    fn observe_local_player_identity(&self, event: &CombatEvent, cache: &mut SessionCache) {
        let identifies_local_player =
            event.effect.type_id == effect_type_id::AREAENTERED || event.effect.effect_id == effect_id::ENTERCOMBAT;
        if !cache.player_initialized
            && identifies_local_player
            && event.source_entity.entity_type == EntityType::Player
            && event.source_entity.log_id != 0
        {
            cache.player.name = event.source_entity.name;
            cache.player.id = event.source_entity.log_id;
        }
    }

    fn register_player_discipline(&self, event: &CombatEvent, cache: &mut SessionCache) {
        // Only register actual players, not companions
        if event.source_entity.entity_type != EntityType::Player {
            return;
        }

        let player = cache.player_disciplines.entry(event.source_entity.log_id).or_default();
        player.id = event.source_entity.log_id;
        player.name = event.source_entity.name;
        player.class_id = event.effect.effect_id;
        player.class_name = resolve(event.effect.effect_name).to_string();
        player.discipline_id = event.effect.discipline_id;
        player.discipline_name = resolve(event.effect.discipline_name).to_string();
        player.discipline_inferred = false;
        player.is_dead = false;
        player.death_time = None;
        player.received_revive_immunity = false;
        player.current_target_id = 0;
        player.last_seen_at = Some(event.timestamp);
        if event.source_entity.health.1 > 0 {
            player.current_hp = event.source_entity.health.0;
            player.max_hp = event.source_entity.health.1;
        }
    }

    /// 8.0 logs item rating (on DisciplineChanged) and durability for each group member at every pull
    /// start; the session registry keeps the latest, the current encounter its own copy.
    fn record_player_gear(&self, event: &CombatEvent, cache: &mut SessionCache) {
        let amount = event.details.resource_amount;
        let is_rating = event.effect.type_id == effect_type_id::DISCIPLINECHANGED;
        if !(is_rating || event.effect.type_id == effect_type_id::AVERAGE_DURABILITY)
            || amount <= 0.0
            || event.source_entity.entity_type != EntityType::Player
        {
            return;
        }
        let id = event.source_entity.log_id;
        let set = |gear: &mut PlayerGear| {
            if is_rating {
                gear.item_rating = Some(amount as u16);
            } else {
                gear.durability = Some(amount);
            }
        };
        // DisciplineChanged registered the player just before; never create a registry entry here
        if let Some(player) = cache.player_disciplines.get_mut(&id) {
            set(&mut player.gear);
        }
        if let Some(enc) = cache.current_encounter_mut() {
            set(enc.gear.entry(id).or_default());
        }
    }

    /// Infer discipline from the abilities used by players whose discipline
    /// is unknown, narrowing the candidates until one is left. Enemy players in PvP never emit DisciplineChanged events,
    /// so this is the only way they get a discipline (and thus a role).
    /// Matches ability activations and damage/heal events, where the log's
    /// source entity is the ability's caster. Effect apply/remove lines are
    /// excluded: RemoveEffect is logged with the *affected* entity as source
    /// while naming the caster's ability, which would misattribute HoT/DoT
    /// recipients.
    fn detect_discipline_from_ability(&self, event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
        let is_activation = event.effect.effect_id == effect_id::ABILITYACTIVATE;
        let is_damage_or_heal = event.effect.type_id == effect_type_id::APPLYEFFECT
            && matches!(event.effect.effect_id, effect_id::DAMAGE | effect_id::HEAL);
        if !(is_activation || is_damage_or_heal)
            || event.source_entity.entity_type != EntityType::Player
            || event.source_entity.log_id == 0
        {
            return;
        }
        if cache
            .player_disciplines
            .get(&event.source_entity.log_id)
            .is_some_and(|p| p.discipline_id != 0)
        {
            return;
        }
        let candidates = cache
            .player_disciplines
            .get(&event.source_entity.log_id)
            .map_or(0, |p| p.discipline_candidates);
        let narrowed = narrow_disciplines(candidates, event.action.action_id, is_activation);
        if narrowed == candidates {
            return;
        }

        let player = cache.player_disciplines.entry(event.source_entity.log_id).or_default();
        player.id = event.source_entity.log_id;
        player.name = event.source_entity.name;
        player.discipline_candidates = narrowed;
        let Some(discipline_id) = resolved_discipline(narrowed) else {
            return;
        };
        player.discipline_id = discipline_id;
        player.discipline_name = Discipline::from_guid(discipline_id)
            .map(|d| d.name().to_string())
            .unwrap_or_default();
        player.discipline_inferred = true;
        player.last_seen_at = Some(event.timestamp);
        if event.source_entity.health.1 > 0 {
            player.current_hp = event.source_entity.health.0;
            player.max_hp = event.source_entity.health.1;
        }

        out.push(GameSignal::DisciplineChanged {
            entity_id: event.source_entity.log_id,
            class_id: player.class_id,
            discipline_id,
            timestamp: event.timestamp,
        });
    }

    /// Keep roster health and freshness current without changing roster
    /// membership: only events carrying a real health payload count.
    fn update_registered_player_health(&self, event: &CombatEvent, cache: &mut SessionCache) {
        for entity in [&event.source_entity, &event.target_entity] {
            if entity.entity_type != EntityType::Player || entity.health.1 <= 0 {
                continue;
            }
            if let Some(player) = cache.player_disciplines.get_mut(&entity.log_id) {
                player.current_hp = entity.health.0;
                player.max_hp = entity.health.1;
                player.last_seen_at = Some(event.timestamp);
            }
        }
    }

    fn update_area_from_event(&self, event: &CombatEvent, cache: &mut SessionCache) {
        let area_changed = event.effect.effect_id != cache.current_area.area_id;
        cache.current_area.area_name = resolve(event.effect.effect_name).to_string();
        cache.current_area.area_id = event.effect.effect_id;
        let server = resolve(event.effect.server);
        if !server.is_empty() {
            cache.current_area.server = server.to_string();
        }
        // Update difficulty: game sends 0 for non-instanced areas and as an initial
        // placeholder before the real value arrives. Only skip the update when staying
        // in the same area (placeholder case); on area change, 0 means open world.
        if event.effect.difficulty_id != 0 {
            cache.current_area.difficulty_id = event.effect.difficulty_id;
            cache.current_area.difficulty_name = resolve(event.effect.difficulty_name).to_string();
        } else if area_changed {
            // New area with no difficulty = open world, clear stale instance difficulty
            cache.current_area.difficulty_id = 0;
            cache.current_area.difficulty_name.clear();
        }
        if area_changed {
            cache.current_area.generation += 1;
            // Evict ability-inferred disciplines at the next encounter boundary
            // (deferred so the outgoing encounter's summary — often finalized by
            // combat timeout well after this AreaEntered — snapshots them first).
            cache.inferred_discipline_eviction_pending = true;
        }
        cache.current_area.entered_at = Some(event.timestamp);
        cache.current_area.entered_at_line = Some(event.line_number);
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // Phase 1: Global Event Handlers
    // ═══════════════════════════════════════════════════════════════════════════

    /// Handle DisciplineChanged events for player initialization and role detection.
    fn handle_discipline_event(&self, event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
        if event.effect.type_id != effect_type_id::DISCIPLINECHANGED {
            return;
        }

        // A discipline batch is sorted by entity ID, not by raid position and
        // not with the local player first. Only update the identity established
        // by AreaEntered or EnterCombat.
        if event.source_entity.log_id == cache.player.id {
            self.update_primary_player(event, cache);
            if cache.player_initialized {
                out.push(GameSignal::PlayerInitialized {
                    entity_id: cache.player.id,
                    name: cache.player.name,
                    timestamp: event.timestamp,
                });
            }
        }

        // Register player discipline in session-level registry
        self.register_player_discipline(event, cache);

        // Emit DisciplineChanged for ALL players (used for raid frame role detection)
        if event.effect.discipline_id != 0 {
            out.push(GameSignal::DisciplineChanged {
                entity_id: event.source_entity.log_id,
                class_id: event.effect.effect_id,
                discipline_id: event.effect.discipline_id,
                timestamp: event.timestamp,
            });
        }
    }

    /// Handle Death and Revive events.
    fn handle_entity_lifecycle(&self, event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
        if event.effect.effect_id == effect_id::DEATH {
            // Check if entity was already marked dead (e.g., synthetic death from 0 HP
            // observation fired on a previous event). If so, skip signal emission to
            // prevent duplicate EntityDeath signals reaching timers, counters, etc.
            let already_dead = cache
                .current_encounter()
                .map(|enc| match event.target_entity.entity_type {
                    EntityType::Player => enc.players.get(&event.target_entity.log_id).is_some_and(|p| p.is_dead),
                    EntityType::Npc | EntityType::Companion => {
                        enc.npcs.get(&event.target_entity.log_id).is_some_and(|n| n.is_dead)
                    }
                    _ => false,
                })
                .unwrap_or(false);

            // Always update state (idempotent) — ensures death_time gets the
            // authoritative timestamp from the real death event
            let local_player_id = cache.player.id;
            if let Some(enc) = cache.current_encounter_mut() {
                enc.set_entity_death(
                    event.target_entity.log_id,
                    &event.target_entity.entity_type,
                    event.timestamp,
                    event.source_entity.log_id,
                );
                enc.check_all_players_dead();
                enc.check_arena_round_outcome(local_player_id);
                record_pvp_death(enc, event, local_player_id);
            }

            // Only emit signal if not already dead (prevents duplicate signals)
            if !already_dead {
                out.push(GameSignal::EntityDeath {
                    entity_id: event.target_entity.log_id,
                    entity_type: event.target_entity.entity_type,
                    npc_id: event.target_entity.class_id,
                    entity_name: resolve(event.target_entity.name).to_string(),
                    killer_id: event.source_entity.log_id,
                    timestamp: event.timestamp,
                });
            }
        } else if event.effect.effect_id == effect_id::REVIVED {
            // Check if this is a battle rez (pending) or OOC revive for the local player
            let is_local_player = event.source_entity.log_id == cache.player.id;
            if is_local_player {
                let battle_rez_pending = cache
                    .current_encounter()
                    .is_some_and(|enc| !enc.battle_rez_casters.is_empty());

                if let Some(enc) = cache.current_encounter_mut() {
                    if battle_rez_pending {
                        // Battle rez landed — clear pending casters, combat continues
                        enc.battle_rez_casters.clear();
                        tracing::debug!("[BATTLE_REZ] Battle rez landed on local player at {}", event.timestamp);
                    } else if enc.state == EncounterState::InCombat {
                        // No battle rez pending — this is an OOC revive (medcenter/probe)
                        enc.local_player_ooc_revive_time = Some(event.timestamp);
                        tracing::info!(
                            "[BATTLE_REZ] OOC revive detected for local player at {}, will end combat",
                            event.timestamp
                        );
                    }
                }
            }

            if let Some(enc) = cache.current_encounter_mut() {
                // Don't process revives after a definitive wipe (all players dead)
                // This prevents post-wipe UI revives from resetting is_dead flags
                if !enc.all_players_dead {
                    enc.set_entity_alive(event.source_entity.log_id, &event.source_entity.entity_type);
                    enc.check_all_players_dead();
                }
            }
            out.push(GameSignal::EntityRevived {
                entity_id: event.source_entity.log_id,
                entity_type: event.source_entity.entity_type,
                npc_id: event.source_entity.class_id,
                timestamp: event.timestamp,
            });
        } else if event.effect.effect_id == effect_id::RECENTLY_REVIVED
            && event.effect.type_id == effect_type_id::APPLYEFFECT
            && event.source_entity.entity_type == EntityType::Player
            // The game reuses RECENTLY_REVIVED as a grace buff outside of medcenter
            // revives: ~5s at the moment of death (0 HP, before the Death event) and
            // on scripted safe-fall/transition drops (alive, any HP). A real medcenter
            // revive is the only case where the apply lands at full HP on a player we
            // have marked dead (the Revived event follows ~3ms after the apply).
            && event.source_entity.health.0 == event.source_entity.health.1
            && cache
                .current_encounter()
                // A medcenter respawn is routine in PvP (a warzone is one
                // encounter); the permanent-death latch is a PvE wipe rule.
                .filter(|enc| !enc.is_pvp())
                .and_then(|enc| enc.players.get(&event.source_entity.log_id))
                .is_some_and(|p| p.is_dead)
        {
            // Player received the revive immunity buff (medcenter/probe revive)
            // Mark them as permanently dead for this encounter
            let is_local_player = event.source_entity.log_id == cache.player.id;
            tracing::debug!(
                "[ENCOUNTER] RECENTLY_REVIVED at {} - player_id: {}, is_local_player: {}",
                event.timestamp,
                event.source_entity.log_id,
                is_local_player
            );
            // Only track revive immunity during active combat
            // Prevents stale timestamps from previous encounters bleeding into new ones
            // (e.g., medcenter revive after a wipe shouldn't affect the next pull)
            if let Some(enc) = cache.current_encounter_mut()
                && enc.state == EncounterState::InCombat
            {
                enc.set_player_revive_immunity(event.source_entity.log_id);

                // Track timestamp for local player (soft-timeout wipe detection)
                if is_local_player {
                    enc.local_player_revive_immunity_time = Some(event.timestamp);
                    // Player chose medcenter over a pending battle rez — clear the casters
                    // so the revive immunity fallback handles it correctly
                    enc.battle_rez_casters.clear();
                }
            }
        }
    }

    /// Detect entity deaths from 0 HP when no explicit death event was logged.
    ///
    /// SWTOR sometimes fails to log death events, particularly in 16-man content.
    /// This checks every entity on every event: if an entity has 0 current HP with
    /// a valid max HP and is tracked but not yet marked dead, we emit a synthetic
    /// `EntityDeath` signal. The `is_dead` flag acts as a latch — once set on the
    /// first 0 HP observation, all subsequent events with that entity at 0 HP are
    /// no-ops, preventing repeated signal firing.
    fn handle_zero_hp_deaths(&self, event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
        for entity in [&event.source_entity, &event.target_entity] {
            // Must have 0 current HP with a valid max HP (not an empty/uninitialized entity)
            if entity.health.0 != 0 || entity.health.1 <= 0 {
                continue;
            }

            // Must have a valid entity ID
            if entity.log_id == 0 {
                continue;
            }

            match entity.entity_type {
                EntityType::Npc | EntityType::Companion => {
                    let Some(enc) = cache.current_encounter_mut() else {
                        continue;
                    };
                    let Some(npc) = enc.npcs.get(&entity.log_id) else {
                        continue;
                    };
                    if npc.is_dead {
                        continue;
                    }

                    let npc_id = npc.class_id;
                    let entity_name = resolve(npc.name).to_string();

                    enc.set_entity_death(entity.log_id, &entity.entity_type, event.timestamp, 0);

                    out.push(GameSignal::EntityDeath {
                        entity_id: entity.log_id,
                        entity_type: entity.entity_type,
                        npc_id,
                        entity_name,
                        killer_id: 0,
                        timestamp: event.timestamp,
                    });
                }
                EntityType::Player => {
                    let local_player_id = cache.player.id;
                    let Some(enc) = cache.current_encounter_mut() else {
                        continue;
                    };
                    let Some(player) = enc.players.get(&entity.log_id) else {
                        continue;
                    };
                    if player.is_dead {
                        continue;
                    }

                    let entity_name = resolve(player.name).to_string();

                    enc.set_entity_death(entity.log_id, &entity.entity_type, event.timestamp, 0);
                    enc.check_all_players_dead();
                    enc.check_arena_round_outcome(local_player_id);

                    out.push(GameSignal::EntityDeath {
                        entity_id: entity.log_id,
                        entity_type: entity.entity_type,
                        npc_id: 0,
                        entity_name,
                        killer_id: 0,
                        timestamp: event.timestamp,
                    });
                }
                _ => {}
            }
        }
    }

    /// Emit `OperationTimerStart` the first time a player is logged inside the
    /// area's `timer_start` region. Cheap: exits on the first `None` until the
    /// area has a pending start, then only inspects player entities with positions.
    fn check_operation_timer_start(&self, event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
        let Some(timer_start) = cache.pending_timer_start() else {
            return;
        };
        let difficulty = Difficulty::from_difficulty_id(cache.current_area.difficulty_id);
        let crossed = [&event.source_entity, &event.target_entity]
            .into_iter()
            .filter(|e| e.entity_type == EntityType::Player && e.log_id != 0)
            .find(|e| e.position.is_some_and(|p| timer_start.matches(difficulty, p)));
        if let Some(player) = crossed {
            cache.mark_timer_start_fired(event.timestamp);
            out.push(GameSignal::OperationTimerStart {
                entity_id: player.log_id,
                timestamp: event.timestamp,
            });
        }
    }

    /// Handle AreaEntered events.
    fn handle_area_transition(&self, event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
        if event.effect.type_id != effect_type_id::AREAENTERED {
            return;
        }

        // Detect character mismatch: if a different player enters an area after the
        // local character was already established, the log file contains data from
        // multiple logins (e.g., hibernation caused a second login to append here).
        if cache.player_initialized && event.source_entity.log_id != 0 && event.source_entity.log_id != cache.player.id
        {
            cache.character_mismatch = true;
        }

        self.update_area_from_event(event, cache);
        cache.pvp_match_over = false;

        // Flashpoint run clocks start on entry rather than at the first pull
        // (the game logs entry twice; the first line carries no difficulty)
        if event.effect.difficulty_id != 0 && crate::game_data::is_flashpoint(event.effect.effect_id) {
            cache.record_timer_start(event.timestamp);
        }
        // The game logs an instance's entry twice; only the line carrying the difficulty opens a visit
        cache.enter_area(event.timestamp, event.effect.difficulty_id != 0);

        // Also update the current encounter's area/difficulty
        // BUT only if the encounter hasn't started combat yet.
        // If combat is active, the encounter should keep its original area info
        // (e.g., when player uses ReturnToMedCenter, we don't want to overwrite
        // the raid area with the medcenter/fleet area)
        let local_id = cache.player.id;
        if let Some(enc) = cache.current_encounter_mut()
            && enc.state == EncounterState::NotStarted
        {
            if event.effect.difficulty_id != 0 {
                let difficulty = crate::game_data::Difficulty::from_difficulty_id(event.effect.difficulty_id);
                let difficulty_id = Some(event.effect.difficulty_id);
                let difficulty_name = Some(resolve(event.effect.difficulty_name).to_string());
                enc.set_difficulty_info(difficulty, difficulty_id, difficulty_name);
            } else {
                // No difficulty = open world, clear any stale instance difficulty
                enc.set_difficulty_info(None, None, None);
            }
            let area_id = if event.effect.effect_id != 0 {
                Some(event.effect.effect_id)
            } else {
                None
            };
            let area_name = Some(resolve(event.effect.effect_name).to_string());
            let area_entered_line = Some(event.line_number);
            enc.set_area(area_id, area_name, area_entered_line);

            // Evict stale players that leaked in via TargetSet/TargetCleared
            // between encounters — they'll be re-discovered once combat starts.
            enc.players.retain(|&id, _| id == local_id);
        }

        out.push(GameSignal::AreaEntered {
            area_id: event.effect.effect_id,
            area_name: resolve(event.effect.effect_name).to_string(),
            difficulty_id: event.effect.difficulty_id,
            difficulty_name: resolve(event.effect.difficulty_name).to_string(),
            timestamp: event.timestamp,
        });
    }

    /// Emit NpcFirstSeen for any NPC instance encountered for the first time.
    /// Tracks by log_id (instance), so each spawn of the same NPC type fires the signal.
    /// The signal includes npc_id (class_id) so timers can match on NPC type.
    fn handle_npc_first_seen(&self, event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
        for entity in [&event.source_entity, &event.target_entity] {
            // Only track NPCs with valid IDs
            if entity.entity_type != EntityType::Npc || entity.class_id == 0 || entity.log_id == 0 {
                continue;
            }

            // Track by log_id (instance) so each spawn is detected
            // Signal includes npc_id (class_id) for timer matching
            if cache.seen_npc_instances.insert(entity.log_id) {
                cache.observe_npc(entity.log_id);
                out.push(GameSignal::NpcFirstSeen {
                    entity_id: entity.log_id, // Unique instance
                    npc_id: entity.class_id,  // NPC type for timer matching
                    entity_name: resolve(entity.name).to_string(),
                    timestamp: event.timestamp,
                });
            }
        }
        // Ahead of boss detection, so a pull in the new instance starts its clock
        if let Some(run_started) = cache.take_instance_reset() {
            out.push(GameSignal::InstanceReset {
                run_started,
                timestamp: event.timestamp,
            });
        }
    }

    /// Detect boss encounters via entity class ID or an optional encounter_trigger.
    /// Entity-based detection runs first; trigger-based detection is a fallback.
    fn handle_boss_detection(&self, event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
        // Gather state from immutable borrow first
        let entities_to_check = [&event.source_entity, &event.target_entity];
        // Only NPCs registered in the encounter (engaged in combat) count
        let registered = {
            let Some(enc) = cache.current_encounter() else {
                return;
            };
            if enc.active_boss_idx().is_some()
                || enc.state != EncounterState::InCombat
                || enc.boss_definitions().is_empty()
            {
                return;
            }
            entities_to_check.map(|e| enc.npcs.contains_key(&e.log_id))
        };

        // ─── Entity-based detection ───────────────────────────────────────────
        for (entity, is_registered) in entities_to_check.into_iter().zip(registered) {
            if entity.entity_type != EntityType::Npc || entity.class_id == 0 || !is_registered {
                continue;
            }
            if let Some(idx) = cache.detect_boss_encounter(entity.class_id) {
                self.do_activate_boss(idx, entity.log_id, entity.class_id, cache, out, event);
                return;
            }
        }

        // ─── Trigger-based detection ──────────────────────────────────────────
        // Uses encounter_trigger (effect_applied / effect_removed / ability_cast / damage_taken / threat_modified).
        // If the definition also has encounter_trigger_fallback_secs, the match is deferred:
        // the index is marked pending and activation waits for the timeout window to pass
        // without a more-specific trigger firing. This lets two definitions share the same
        // event type and distinguish by the presence/absence of a specific value.
        let (immediate_idx, pending_idx) = {
            let Some(enc) = cache.current_encounter() else {
                return;
            };
            let local_player_id = Some(cache.player.id).filter(|&id| id != 0);
            let defs = enc.boss_definitions_arc();
            let empty_boss_ids = std::collections::HashSet::new();
            let mut immediate = None;
            let mut pending = None;
            for (idx, def) in defs.iter().enumerate() {
                let Some(trigger) = def.encounter_trigger.as_ref() else {
                    continue;
                };
                if !def.enabled {
                    continue;
                }
                let filter_ctx = super::trigger_eval::FilterContext {
                    entities: &def.entities,
                    local_player_id,
                    current_target_id: None,
                    boss_entity_ids: &empty_boss_ids,
                    entity_positions: enc.entity_positions(),
                    pvp_factions: enc.pvp_faction_share(),
                };
                if super::trigger_eval::check_event_trigger(trigger, event, Some(&filter_ctx)) {
                    if def.encounter_trigger_fallback_secs.is_some() {
                        pending = Some(idx);
                    } else {
                        immediate = Some(idx);
                        break;
                    }
                }
            }
            (immediate, pending)
        };

        if let Some(idx) = pending_idx
            && let Some(enc) = cache.current_encounter_mut()
        {
            enc.boss_encounter_triggers_pending.insert(idx);
        }

        if let Some(idx) = immediate_idx
            && cache.activate_boss_by_idx(idx)
        {
            let (entity_id, npc_id) = (event.source_entity.log_id, event.source_entity.class_id);
            self.do_activate_boss(idx, entity_id, npc_id, cache, out, event);
            return;
        }

        // ─── Fallback timeout detection ───────────────────────────────────────
        // Fires after N seconds only if the definition's encounter_trigger was seen
        // (marked pending above) but no higher-priority trigger claimed the encounter.
        let fallback_idx = {
            let Some(enc) = cache.current_encounter() else {
                return;
            };
            if enc.boss_encounter_triggers_pending.is_empty() {
                return;
            }
            let combat_secs = enc.compute_combat_time_secs(event.timestamp).unwrap_or(0.0);
            let defs = enc.boss_definitions_arc();
            defs.iter().enumerate().find_map(|(idx, def)| {
                let threshold = def.encounter_trigger_fallback_secs?;
                if def.enabled && combat_secs >= threshold && enc.boss_encounter_triggers_pending.contains(&idx) {
                    Some(idx)
                } else {
                    None
                }
            })
        };

        if let Some(idx) = fallback_idx
            && cache.activate_boss_by_idx(idx)
        {
            let (entity_id, npc_id) = (event.source_entity.log_id, event.source_entity.class_id);
            self.do_activate_boss(idx, entity_id, npc_id, cache, out, event);
        }
    }

    /// Shared activation logic for both entity-based and trigger-based detection.
    /// Assumes the active boss index has already been set on the encounter.
    fn do_activate_boss(
        &self,
        idx: usize,
        entity_id: i64,
        npc_id: i64,
        cache: &mut SessionCache,
        out: &mut Vec<GameSignal>,
        event: &CombatEvent,
    ) {
        let Some(enc) = cache.current_encounter_mut() else {
            tracing::error!("BUG: encounter missing in do_activate_boss");
            return;
        };
        let def = &enc.boss_definitions()[idx];
        let challenges = def.challenges.clone();
        let counters = def.counters.clone();
        let entities = def.entities.clone();
        let npc_ids: Vec<i64> = def.boss_npc_ids().collect();
        let def_id = def.id.clone();
        let boss_name = def.name.clone();
        let initial_phase = def.initial_phase(enc.difficulty).cloned();

        enc.boss_encounter_triggers_pending.clear();
        enc.set_boss(ActiveBoss {
            definition_id: def_id.clone(),
            name: boss_name.clone(),
            entity_id,
            max_hp: 0,
            current_hp: 0,
        });

        let current_difficulty = enc.difficulty.as_ref();
        enc.challenge_tracker.start(
            challenges,
            entities,
            npc_ids.clone(),
            event.timestamp,
            current_difficulty,
        );
        if let Some(ref initial) = initial_phase {
            enc.challenge_tracker.set_phase(&initial.id, event.timestamp);
        }

        out.push(GameSignal::BossEncounterDetected {
            definition_id: def_id.clone(),
            boss_name,
            definition_idx: idx,
            entity_id,
            npc_id,
            boss_npc_class_ids: npc_ids,
            timestamp: event.timestamp,
        });

        if let Some(ref initial) = initial_phase {
            enc.set_phase(&initial.id, event.timestamp);
            enc.reset_counters_to_initial(&initial.resets_counters, &counters);
            out.push(GameSignal::PhaseChanged {
                boss_id: def_id,
                old_phase: None,
                new_phase: initial.id.clone(),
                timestamp: event.timestamp,
            });
        }
    }

    /// Track boss HP changes and evaluate phase transitions.
    fn handle_boss_hp_and_phases(&self, event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
        // No active boss encounter
        let Some(enc) = cache.current_encounter() else {
            return;
        };
        let Some(def_idx) = enc.active_boss_idx() else {
            return;
        };

        // Update HP for entities that are boss NPCs.
        // Prefer the target entity's HP snapshot (more accurate for the entity being acted upon).
        // Only fall back to source entity HP if the NPC has no prior HP recorded (first sighting).
        for (entity, is_target) in [(&event.target_entity, true), (&event.source_entity, false)] {
            if entity.entity_type != EntityType::Npc || entity.class_id == 0 {
                continue;
            }

            // Check if this NPC is part of the active boss encounter
            let Some(enc) = cache.current_encounter() else {
                tracing::error!("BUG: encounter missing in handle_boss_hp_and_phases loop");
                continue;
            };
            let def = &enc.boss_definitions()[def_idx];
            if !def.matches_npc_id(entity.class_id) {
                continue;
            }

            // Source entity HP is only used as a fallback when the NPC has no prior HP.
            // Once we have a target-derived HP reading, ignore source snapshots (often stale).
            if !is_target && enc.npc_has_hp(entity.log_id) {
                continue;
            }

            let (current_hp, max_hp) = (entity.health.0, entity.health.1);
            if max_hp <= 0 {
                continue;
            }

            // Update boss state and check if HP changed
            let Some(enc) = cache.current_encounter_mut() else {
                tracing::error!("BUG: encounter missing in handle_boss_hp_and_phases loop (mut)");
                continue;
            };
            if let Some((old_hp, new_hp)) = enc.update_entity_hp(entity.log_id, current_hp, max_hp) {
                out.push(GameSignal::BossHpChanged {
                    entity_id: entity.log_id,
                    npc_id: entity.class_id,
                    entity_name: resolve(entity.name).to_string(),
                    current_hp,
                    max_hp,
                    old_hp_percent: old_hp,
                    new_hp_percent: new_hp,
                    timestamp: event.timestamp,
                });

                // Check for HP-based phase transitions
                out.extend(phase::check_hp_phase_transitions(
                    cache,
                    old_hp,
                    new_hp,
                    entity.class_id,
                    resolve(entity.name),
                    event.timestamp,
                ));
            }
        }
    }

    /// Evaluate shield start/end triggers against the emitted signal vec and update
    /// boss shield state (activate, deactivate, deplete).
    ///
    /// This runs after Phase 2 signal emission so that all `GameSignal` variants —
    /// including `PhaseChanged`, `CounterChanged`, `TimerExpires`, etc. — are
    /// available for `start_trigger` / `end_trigger` matching.
    pub(crate) fn check_shield_triggers(&self, signals: &[GameSignal], cache: &mut SessionCache) {
        let Some(enc) = cache.current_encounter() else {
            return;
        };
        let Some(def_idx) = enc.active_boss_idx() else {
            return;
        };
        let difficulty = enc.difficulty;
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
                                    changes.push(ShieldChange::Activate(
                                        log_id,
                                        entity.name.clone(),
                                        shield_idx,
                                        total,
                                    ));
                                } else {
                                    // Non-NPC signals (timer/phase/counter/combat_start)
                                    // activate on every matching live instance.
                                    // Roster-based match: prefer class_id lookup
                                    // against entity.ids (locale-independent, IDs are
                                    // the same across DE/FR/EN clients). Fall back to
                                    // case-insensitive name match for entities
                                    // without configured ids.
                                    for npc in enc.npcs.values().filter(|n| !n.is_dead) {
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
                                for (log_id, entity_name, idx) in enc.boss_shields.keys() {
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
                    enc.activate_shield(npc_id, &entity_name, idx, total);
                }
                ShieldChange::Deactivate(npc_id, entity_name, idx) => {
                    enc.deactivate_shield(npc_id, &entity_name, idx);
                }
                ShieldChange::Absorb(npc_id, amount) => {
                    enc.absorb_shield_damage(npc_id, amount);
                }
            }
        }
    }

    /// Check for victory trigger on special encounters (e.g., Coratanni, Terror from Beyond).
    /// Updates encounter.victory_triggered when the trigger fires.
    /// Supports all trigger types including ability casts, HP thresholds, and composite triggers.
    /// Optionally filtered by difficulty (e.g., Trandoshan Squad only has victory trigger on Master).
    fn handle_victory_trigger(&self, event: &CombatEvent, signals: &[GameSignal], cache: &mut SessionCache) {
        let Some(enc) = cache.current_encounter() else {
            return;
        };
        if !enc.victory_trigger_armed() {
            return;
        }
        let Some(boss_def) = enc.active_boss_definition() else {
            return;
        };

        // Build filter context for source/target checking
        let boss_ids = enc.boss_entity_ids();
        let local_player_id = Some(cache.player.id).filter(|&id| id != 0);
        let current_target_id = local_player_id.and_then(|pid| enc.local_player_target_id(pid));
        let filter_ctx = super::trigger_eval::FilterContext {
            entities: &boss_def.entities,
            local_player_id,
            current_target_id,
            boss_entity_ids: boss_ids.as_ref(),
            entity_positions: enc.entity_positions(),
            pvp_factions: enc.pvp_faction_share(),
        };

        // Check if trigger matches (needs immutable borrow)
        let trigger_fired = if let Some(ref trigger) = boss_def.victory_trigger {
            super::trigger_eval::check_event_trigger(trigger, event, Some(&filter_ctx))
                || super::trigger_eval::check_signal_trigger(trigger, signals, &filter_ctx)
        } else {
            false
        };

        // Update state if triggered (needs mutable borrow)
        if trigger_fired && let Some(enc) = cache.current_encounter_mut() {
            enc.victory_triggered = true;
            enc.victory_triggered_at = Some(event.timestamp);
        }
    }

    fn handle_target_changed(&self, event: &CombatEvent, cache: &mut SessionCache, out: &mut Vec<GameSignal>) {
        match event.effect.effect_id {
            effect_id::TARGETSET => {
                out.push(GameSignal::TargetChanged {
                    source_id: event.source_entity.log_id,
                    source_entity_type: event.source_entity.entity_type,
                    source_npc_id: event.source_entity.class_id,
                    source_name: event.source_entity.name,
                    target_id: event.target_entity.log_id,
                    target_entity_type: event.target_entity.entity_type,
                    target_name: event.target_entity.name,
                    target_npc_id: event.target_entity.class_id,
                    timestamp: event.timestamp,
                });
                if let Some(enc) = cache.current_encounter_mut() {
                    // Ensure entity is tracked before setting target
                    enc.track_event_entities(event);
                    enc.set_entity_target(event.source_entity.log_id, event.target_entity.log_id);
                }
            }
            effect_id::TARGETCLEARED => {
                out.push(GameSignal::TargetCleared {
                    source_id: event.source_entity.log_id,
                    timestamp: event.timestamp,
                });
                if let Some(enc) = cache.current_encounter_mut() {
                    // Ensure entity is tracked before clearing target
                    enc.track_event_entities(event);
                    enc.clear_entity_target(event.source_entity.log_id);
                }
            }
            _ => {}
        }
    }

    /// Track battle rez casts targeting the local player.
    ///
    /// Records the caster in `battle_rez_casters` when a battle rez is activated targeting
    /// the local player, and drops that caster on their own interrupt/cancel. The REVIVED handler in `handle_entity_lifecycle`
    /// checks this flag to distinguish battle rez (combat continues) from OOC revive
    /// (combat should end).
    fn handle_battle_rez_tracking(&self, event: &CombatEvent, cache: &mut SessionCache) {
        let eid = event.effect.effect_id;

        // A) Battle rez activated — check if caster is targeting local player
        if eid == effect_id::ABILITYACTIVATE && BATTLE_REZ_ABILITY_IDS.contains(&event.action.action_id) {
            let caster = event.source_entity.log_id;
            let local = cache.player.id;
            if let Some(enc) = cache.current_encounter_mut()
                && (enc.get_current_target(caster) == Some(local) || enc.battle_rez_implies_local(caster, local))
            {
                if !enc.battle_rez_casters.contains(&caster) {
                    enc.battle_rez_casters.push(caster);
                }
                tracing::debug!("[BATTLE_REZ] Pending battle rez on local player at {}", event.timestamp);
            }
            return;
        }

        // B) Battle rez interrupted or canceled — drop that caster only; another
        // caster's rez may still be pending (the game cancels the redundant cast)
        if (eid == effect_id::ABILITYINTERRUPT || eid == effect_id::ABILITYCANCEL)
            && BATTLE_REZ_ABILITY_IDS.contains(&event.action.action_id)
        {
            let caster = event.source_entity.log_id;
            if let Some(enc) = cache.current_encounter_mut()
                && let Some(idx) = enc.battle_rez_casters.iter().position(|&c| c == caster)
            {
                enc.battle_rez_casters.swap_remove(idx);
                tracing::debug!("[BATTLE_REZ] Battle rez canceled/interrupted at {}", event.timestamp);
            }
            return;
        }

        // C) Scripted revive effect applied to local player (e.g., Boon of the Spirit on Revan)
        if event.effect.type_id == effect_type_id::APPLYEFFECT
            && SCRIPTED_REVIVE_EFFECT_IDS.contains(&eid)
            && event.source_entity.log_id == cache.player.id
            && let Some(enc) = cache.current_encounter_mut()
        {
            // Scripted revives have no caster to cancel; key them by the effect id
            if !enc.battle_rez_casters.contains(&eid) {
                enc.battle_rez_casters.push(eid);
            }
            tracing::debug!(
                "[BATTLE_REZ] Scripted revive effect on local player at {}",
                event.timestamp
            );
        }
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // Phase 2: Signal Emission (pure transformation, no state changes)
    // ═══════════════════════════════════════════════════════════════════════════

    /// Emit signals for effect application/removal/charge changes.
    /// Pure transformation - no encounter state modification.
    fn emit_effect_signals(&self, event: &CombatEvent, out: &mut Vec<GameSignal>) {
        match event.effect.type_id {
            effect_type_id::APPLYEFFECT => {
                if event.target_entity.entity_type == EntityType::Empty {
                    return;
                }
                let charges = if event.details.charges > 0 {
                    Some(correct_apply_charges(
                        event.effect.effect_id,
                        event.details.charges as u8,
                    ))
                } else {
                    None
                };
                out.push(GameSignal::EffectApplied {
                    effect_id: event.effect.effect_id,
                    effect_name: event.effect.effect_name,
                    action_id: event.action.action_id,
                    action_name: event.action.name,
                    source_id: event.source_entity.log_id,
                    source_name: event.source_entity.name,
                    source_entity_type: event.source_entity.entity_type,
                    source_npc_id: event.source_entity.class_id,
                    target_id: event.target_entity.log_id,
                    target_name: event.target_entity.name,
                    target_entity_type: event.target_entity.entity_type,
                    target_npc_id: event.target_entity.class_id,
                    timestamp: event.timestamp,
                    charges,
                });
            }
            effect_type_id::REMOVEEFFECT => {
                if event.target_entity.entity_type == EntityType::Empty {
                    return;
                }
                out.push(GameSignal::EffectRemoved {
                    effect_id: event.effect.effect_id,
                    effect_name: event.effect.effect_name,
                    action_id: event.action.action_id,
                    action_name: event.action.name,
                    source_id: event.source_entity.log_id,
                    source_entity_type: event.source_entity.entity_type,
                    source_name: event.source_entity.name,
                    source_npc_id: event.source_entity.class_id,
                    target_id: event.target_entity.log_id,
                    target_entity_type: event.target_entity.entity_type,
                    target_name: event.target_entity.name,
                    target_npc_id: event.target_entity.class_id,
                    timestamp: event.timestamp,
                });
            }
            effect_type_id::MODIFYCHARGES => {
                if event.target_entity.entity_type == EntityType::Empty {
                    return;
                }
                out.push(GameSignal::EffectChargesChanged {
                    effect_id: event.effect.effect_id,
                    effect_name: event.effect.effect_name,
                    action_id: event.action.action_id,
                    action_name: event.action.name,
                    source_id: event.source_entity.log_id,
                    source_entity_type: event.source_entity.entity_type,
                    source_name: event.source_entity.name,
                    source_npc_id: event.source_entity.class_id,
                    target_id: event.target_entity.log_id,
                    target_entity_type: event.target_entity.entity_type,
                    target_name: event.target_entity.name,
                    target_npc_id: event.target_entity.class_id,
                    timestamp: event.timestamp,
                    charges: event.details.charges as u8,
                });
            }
            effect_type_id::SPEND => {
                out.push(GameSignal::ResourceSpent {
                    source_id: event.source_entity.log_id,
                    source_entity_type: event.source_entity.entity_type,
                    amount: event.details.resource_amount,
                    timestamp: event.timestamp,
                });
            }
            _ => {}
        }
    }

    /// Emit signals for ability activations and target changes.
    /// Resolves the actual target from encounter state when the combat log
    /// reports self-targeting (which SWTOR does for most AbilityActivate events).
    fn emit_action_signals(&self, event: &CombatEvent, cache: &SessionCache, out: &mut Vec<GameSignal>) {
        let eid = event.effect.effect_id;

        // Ability activation
        if eid == effect_id::ABILITYACTIVATE {
            let source_id = event.source_entity.log_id;
            let raw_target_id = event.target_entity.log_id;

            // Resolve actual target: SWTOR reports self as target for most abilities.
            // When target == source or target == 0, look up the caster's real target
            // from the encounter's tracked target state.
            let is_self_or_empty = raw_target_id == 0 || raw_target_id == source_id;
            let (target_id, target_entity_type, target_name, target_npc_id) = if is_self_or_empty {
                if let Some(resolved_id) = cache.current_encounter().and_then(|e| e.get_current_target(source_id)) {
                    let enc = cache.current_encounter().unwrap();
                    if let Some(player) = enc.players.get(&resolved_id) {
                        (resolved_id, EntityType::Player, player.name, 0)
                    } else if let Some(npc) = enc.npcs.get(&resolved_id) {
                        (resolved_id, npc.entity_type, npc.name, npc.class_id)
                    } else {
                        // Target exists but not in our roster — use source info as fallback
                        (
                            source_id,
                            event.source_entity.entity_type,
                            event.source_entity.name,
                            event.source_entity.class_id,
                        )
                    }
                } else {
                    // No encounter or no target tracked — default to self
                    (
                        source_id,
                        event.source_entity.entity_type,
                        event.source_entity.name,
                        event.source_entity.class_id,
                    )
                }
            } else {
                (
                    raw_target_id,
                    event.target_entity.entity_type,
                    event.target_entity.name,
                    event.target_entity.class_id,
                )
            };

            out.push(GameSignal::AbilityActivated {
                ability_id: event.action.action_id,
                ability_name: event.action.name,
                source_id,
                source_entity_type: event.source_entity.entity_type,
                source_name: event.source_entity.name,
                source_npc_id: event.source_entity.class_id,
                target_id,
                target_entity_type,
                target_name,
                target_npc_id,
                timestamp: event.timestamp,
            });
        } else if matches!(
            eid,
            effect_id::FAILEDEFFECT | effect_id::ABILITYINTERRUPT | effect_id::ABILITYCANCEL
        ) && event.source_entity.entity_type == EntityType::Npc
        {
            out.push(GameSignal::AbilityFailed {
                ability_id: event.action.action_id,
                source_id: event.source_entity.log_id,
                source_npc_id: event.source_entity.class_id,
                timestamp: event.timestamp,
            });
        }
    }

    /// Emit signals for damage events (tank buster detection, raid-wide damage, etc.).
    /// Pure transformation - no encounter state modification.
    fn emit_damage_signals(&self, event: &CombatEvent, out: &mut Vec<GameSignal>) {
        // Only emit for damage during APPLYEFFECT
        if event.effect.type_id != effect_type_id::APPLYEFFECT || event.effect.effect_id != effect_id::DAMAGE {
            return;
        }

        // Require a target. The source may be Empty (environmental damage logs
        // `[]` as source); it passes through with log_id/class_id 0 so triggers
        // can match it with `source = { selector = [0] }`, mirroring the
        // raw-event path used by phases and victory triggers.
        if event.target_entity.entity_type == EntityType::Empty {
            return;
        }

        out.push(GameSignal::DamageTaken {
            ability_id: event.action.action_id,
            ability_name: event.action.name,
            source_id: event.source_entity.log_id,
            source_entity_type: event.source_entity.entity_type,
            source_name: event.source_entity.name,
            source_npc_id: event.source_entity.class_id,
            target_id: event.target_entity.log_id,
            target_entity_type: event.target_entity.entity_type,
            target_name: event.target_entity.name,
            target_npc_id: event.target_entity.class_id,
            timestamp: event.timestamp,
            absorbed: event.details.dmg_absorbed,
            defense_type_id: event.details.trigger_defense_type(),
            is_crit: event.details.is_crit,
        });
    }

    /// Emit signals for healing events (for effect refresh on heal completion).
    /// Pure transformation - no encounter state modification.
    fn emit_healing_signals(&self, event: &CombatEvent, out: &mut Vec<GameSignal>) {
        // Only emit for heals during APPLYEFFECT
        if event.effect.type_id != effect_type_id::APPLYEFFECT || event.effect.effect_id != effect_id::HEAL {
            return;
        }

        // Require a target. The source may be Empty (environmental damage logs
        // `[]` as source); it passes through with log_id/class_id 0 so triggers
        // can match it with `source = { selector = [0] }`, mirroring the
        // raw-event path used by phases and victory triggers.
        if event.target_entity.entity_type == EntityType::Empty {
            return;
        }

        out.push(GameSignal::HealingDone {
            ability_id: event.action.action_id,
            ability_name: event.action.name,
            source_id: event.source_entity.log_id,
            source_entity_type: event.source_entity.entity_type,
            source_name: event.source_entity.name,
            source_npc_id: event.source_entity.class_id,
            target_id: event.target_entity.log_id,
            target_entity_type: event.target_entity.entity_type,
            target_name: event.target_entity.name,
            target_npc_id: event.target_entity.class_id,
            is_crit: event.details.is_crit,
            timestamp: event.timestamp,
        });
    }

    /// Emit signals for threat modification events (MODIFYTHREAT and TAUNT).
    /// Pure transformation - no encounter state modification.
    fn emit_threat_signals(&self, event: &CombatEvent, out: &mut Vec<GameSignal>) {
        // MODIFYTHREAT and TAUNT are EVENT type events distinguished by effect_id
        if event.effect.type_id != effect_type_id::EVENT {
            return;
        }
        if event.effect.effect_id != effect_id::MODIFYTHREAT && event.effect.effect_id != effect_id::TAUNT {
            return;
        }

        if event.source_entity.entity_type == EntityType::Empty || event.target_entity.entity_type == EntityType::Empty
        {
            return;
        }

        out.push(GameSignal::ThreatModified {
            ability_id: event.action.action_id,
            ability_name: event.action.name,
            source_id: event.source_entity.log_id,
            source_entity_type: event.source_entity.entity_type,
            source_name: event.source_entity.name,
            source_npc_id: event.source_entity.class_id,
            target_id: event.target_entity.log_id,
            target_entity_type: event.target_entity.entity_type,
            target_name: event.target_entity.name,
            target_npc_id: event.target_entity.class_id,
            threat: event.details.threat,
            timestamp: event.timestamp,
        });
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Victory Trigger Checking
// ═══════════════════════════════════════════════════════════════════════════

// Victory trigger evaluation now uses the unified trigger_eval functions.
// See the call site in handle_victory_trigger() above.

// ═══════════════════════════════════════════════════════════════════════════
// Shield Signal Matching
// ═══════════════════════════════════════════════════════════════════════════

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

/// Scoreboard kills/deaths for the local player. Counted on the real Death line
/// (one per death in PvP logs), not behind `already_dead`: the 0-HP synthetic
/// death usually marks the target dead on the killing hit, before this line.
fn record_pvp_death(enc: &mut crate::encounter::CombatEncounter, event: &CombatEvent, local_id: i64) {
    if !enc.is_pvp() || enc.state != EncounterState::InCombat || event.target_entity.entity_type != EntityType::Player {
        return;
    }
    let target_id = event.target_entity.log_id;
    if target_id == local_id {
        enc.pvp_score.record_local_death();
    } else if enc.pvp_factions.faction_of(target_id, local_id) == Some(crate::encounter::PvpFaction::Enemy) {
        enc.pvp_score
            .record_enemy_death(target_id, event.source_entity.log_id, local_id, event.timestamp);
    }
}

/// Medal count is a running value the game reports, not a sum, so it's read in
/// every encounter state (awards can land right at round/match end). Runs
/// before `handle_area_transition` so `current_area` is still the old area.
fn track_pvp_medals(event: &CombatEvent, cache: &mut SessionCache) {
    if event.effect.type_id == effect_type_id::AREAENTERED {
        // A new match; re-entering the same area (Voidstar round swap) continues it
        if crate::game_data::is_pvp_area(event.effect.effect_id) && event.effect.effect_id != cache.current_area.area_id
        {
            cache.pvp_medals = 0;
        }
    } else if event.effect.effect_id == crate::game_data::MEDALS_EFFECT_ID
        && event.target_entity.log_id == cache.player.id
        && (event.effect.type_id == effect_type_id::APPLYEFFECT
            || event.effect.type_id == effect_type_id::MODIFYCHARGES)
    {
        let medals = event.details.charges.max(0) as u32;
        cache.pvp_medals = medals;
        // Also on the fight itself, so it survives an area change before it ends
        if let Some(enc) = cache.current_encounter_mut()
            && enc.is_pvp()
            && enc.state == EncounterState::InCombat
        {
            enc.pvp_score.medals = medals;
        }
    }
}

/// Feed shield applies/removes to the tracker and attribute this event's absorb.
/// Tank shield procs without an effective amount are the tank's own
/// mitigation, not a cast shield.
fn track_shields(event: &CombatEvent, cache: &mut SessionCache) {
    let source_rating = cache
        .player_disciplines
        .get(&event.source_entity.log_id)
        .and_then(|p| p.gear.item_rating);
    let shields = &mut cache.shields;
    shields.clear_credits();
    shields.resolve_recast(event.timestamp);
    let (source, target) = (event.source_entity.log_id, event.target_entity.log_id);
    match event.effect.type_id {
        effect_type_id::EVENT if event.effect.effect_id == effect_id::ABILITYACTIVATE => {
            shields.recast(source, event.action.action_id, event.timestamp);
        }
        effect_type_id::APPLYEFFECT if event.target_entity.entity_type != EntityType::Empty => {
            if event.effect.effect_id == effect_id::DAMAGE {
                let d = &event.details;
                let natural = d.defense_type_id == defense_type::SHIELD && d.dmg_effective == d.dmg_amount;
                if d.dmg_absorbed > 0 && !natural {
                    shields.attribute(target, d.dmg_absorbed as i64, d.dmg_effective == 0, event.timestamp);
                } else if d.dmg_amount == 0
                    && d.dmg_absorbed == 0
                    && matches!(d.defense_type_id, defense_type::SHIELD | defense_type::REFLECTED)
                {
                    // Fully absorbed by a breaking shield, no amount logged
                    shields.attribute_unlogged_break(target, event.timestamp);
                }
            } else {
                shields.apply(
                    target,
                    event.effect.effect_id,
                    source,
                    event.details.charges,
                    source_rating,
                    event.timestamp,
                );
            }
        }
        effect_type_id::REMOVEEFFECT if event.source_entity.entity_type != EntityType::Empty => {
            shields.remove(target, event.effect.effect_id, source, event.timestamp);
        }
        _ => {}
    }
}
