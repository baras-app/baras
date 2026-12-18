//! Unified combat encounter state
//!
//! CombatEncounter merges the previous Encounter (metrics, entity tracking) and
//! BossEncounterState (phases, counters, HP) into a single source of truth.
//!
//! This simplifies the architecture by:
//! - Eliminating state duplication between SessionCache and TimerManager
//! - Providing clean historical mode support (phases work without Timer/Effect managers)
//! - Centralizing all combat state in one place

use std::sync::Arc;

use chrono::NaiveDateTime;
use hashbrown::{HashMap, HashSet};

use crate::combat_log::CombatEvent;
use crate::dsl::LoadedBoss;
use crate::game_data::{Discipline, PvpAreaKind, defense_type, effect_id};

use super::EncounterState;
use super::challenges::ChallengeTracker;
use super::identification::Identification;
use super::mechanics::{self, MechanicsState};
use super::metrics::MetricAccumulator;
use super::pvp::PvpState;
use super::revives::ReviveTracker;
use super::roster::{PlayerInfo, Roster};

/// Unified combat encounter tracking all state, metrics, and boss information
#[derive(Debug, Clone)]
pub struct CombatEncounter {
    // ─── Identity ───────────────────────────────────────────────────────────
    /// Unique encounter ID
    pub id: u64,
    /// Which fight this is: area, difficulty, definitions and the active boss
    pub ident: Identification,

    // ─── Mechanics ──────────────────────────────────────────────────────────
    /// Phase, counters, effect stacks and boss shields of the active definition
    pub mechanics: MechanicsState,

    // ─── Combat State ───────────────────────────────────────────────────────
    /// Elapsed combat time in seconds
    pub combat_time_secs: f32,

    // ─── Combat State (from Encounter) ──────────────────────────────────────
    /// Current encounter state
    pub state: EncounterState,
    /// When combat started
    pub enter_combat_time: Option<NaiveDateTime>,
    /// When combat ended
    pub exit_combat_time: Option<NaiveDateTime>,
    /// Last combat activity timestamp
    pub last_damage_time: Option<NaiveDateTime>,

    // ─── Roster ─────────────────────────────────────────────────────────────
    pub roster: Roster,

    pub ended_by_reset: bool,
    /// Whether the boss's victory trigger has fired. Decides success; for
    /// `hold_combat_until_victory` bosses it also lets ExitCombat end the pull.
    pub victory_triggered: bool,
    /// Timestamp when the victory trigger fired (used as encounter end time)
    pub victory_triggered_at: Option<NaiveDateTime>,
    /// Local player revive classification (battle rez, medcenter, out of combat)
    pub revives: ReviveTracker,
    /// Most recent ExitCombat timestamp (warzones only). Warzone matches never
    /// split on ExitCombat; when the player zones out, the encounter end is
    /// backdated to the final ExitCombat seen.
    pub last_exit_combat_time: Option<NaiveDateTime>,
    /// Dummy parses only: local player's last damage after ExitCombat (grace window).
    /// Extends the end so duration/APM match Parsely (EnterCombat → last damage).
    pub grace_damage_end: Option<NaiveDateTime>,
    /// Dummy parses only: sources of grace-window ability activations, counted as
    /// actions once a later local-player damage event moves the end past them.
    grace_actions: Vec<i64>,

    // ─── PvP ────────────────────────────────────────────────────────────────
    pub pvp: PvpState,

    // ─── Metrics ────────────────────────────────────────────────────────────
    /// Accumulated damage/healing/etc. data by entity ID
    pub accumulated_data: HashMap<i64, MetricAccumulator>,
    /// Damage taken by the local player, attributed per source entity
    pub incoming_damage: super::metrics::IncomingDamageTracker,
    /// Challenge metrics for boss encounters
    pub challenges: ChallengeTracker,

    // ─── Line Number Tracking (for per-encounter Parsely uploads) ────────────
    /// Line number of the first event accumulated for this encounter
    pub first_event_line: Option<u64>,
    /// Line number of the last event accumulated (includes grace period events)
    pub last_event_line: Option<u64>,
}

impl CombatEncounter {
    /// Create a new combat encounter
    pub fn new(id: u64) -> Self {
        Self {
            id,
            ident: Identification::default(),

            mechanics: MechanicsState::default(),
            combat_time_secs: 0.0,

            // Combat state
            state: EncounterState::NotStarted,
            enter_combat_time: None,
            exit_combat_time: None,
            last_damage_time: None,

            roster: Roster::default(),
            ended_by_reset: false,
            victory_triggered: false,
            victory_triggered_at: None,
            revives: ReviveTracker::default(),
            last_exit_combat_time: None,
            grace_damage_end: None,
            grace_actions: Vec::new(),
            pvp: PvpState::default(),

            // Metrics
            accumulated_data: HashMap::new(),
            incoming_damage: Default::default(),
            challenges: ChallengeTracker::new(),

            // Line number tracking
            first_event_line: None,
            last_event_line: None,
        }
    }

    // ─── Identification pass-throughs (read all over timers, effects and the app) ──

    pub fn boss_definitions(&self) -> &[LoadedBoss] {
        self.ident.boss_definitions()
    }

    pub fn boss_definitions_arc(&self) -> Arc<Vec<LoadedBoss>> {
        self.ident.boss_definitions_arc()
    }

    pub fn active_boss_definition(&self) -> Option<&LoadedBoss> {
        self.ident.active_boss_definition()
    }

    pub fn active_boss_idx(&self) -> Option<usize> {
        self.ident.active_boss_idx()
    }

    pub fn pvp_kind(&self) -> Option<PvpAreaKind> {
        self.ident.pvp_kind()
    }

    pub fn is_warzone(&self) -> bool {
        self.ident.is_warzone()
    }

    pub fn is_pvp(&self) -> bool {
        self.ident.is_pvp()
    }

    /// Create with a pre-registered local player
    pub fn with_player(id: u64, mut player: PlayerInfo) -> Self {
        let mut enc = Self::new(id);
        // Clear per-encounter flags when starting a new encounter
        tracing::debug!(
            "[ENCOUNTER] Creating new encounter {} with player {} - clearing revive_immunity (was: {})",
            id,
            player.id,
            player.received_revive_immunity
        );
        player.received_revive_immunity = false;
        player.is_dead = false;
        player.death_time = None;
        enc.roster.players.insert(player.id, player);
        enc
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Boss Definitions
    // ═══════════════════════════════════════════════════════════════════════

    /// Whether the active boss's victory trigger may fire right now: it has
    /// one, it applies to this difficulty (an unknown difficulty counts), its
    /// `victory_conditions` hold, and a `wipe_revokes_victory` boss hasn't wiped.
    pub fn victory_trigger_armed(&self) -> bool {
        let Some(boss) = self.active_boss_definition() else {
            return false;
        };
        if boss.victory_trigger.is_none() {
            return false;
        }
        // The effects this boss sheds while it resets must not read as a kill
        if boss.wipe_revokes_victory && self.roster.all_players_dead {
            return false;
        }
        if !boss.victory_trigger_difficulties.is_empty() {
            let matches = self
                .ident
                .difficulty
                .as_ref()
                .map(|d| {
                    boss.victory_trigger_difficulties
                        .iter()
                        .any(|vd| d.matches_config_key(vd))
                })
                .unwrap_or(true);
            if !matches {
                return false;
            }
        }
        boss.victory_conditions.is_empty() || mechanics::evaluate_conditions(self, &boss.victory_conditions)
    }

    /// Whether the victory trigger fired, counting a `combat_end` branch as
    /// firing when the pull ends with the trigger armed (e.g. every attractor
    /// dead). Only meaningful once the encounter has ended, which is the only
    /// time success is decided.
    pub fn victory_reached(&self) -> bool {
        self.victory_triggered
            || (self
                .active_boss_definition()
                .and_then(|b| b.victory_trigger.as_ref())
                .is_some_and(|t| t.contains_combat_end())
                && self.victory_trigger_armed())
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Boss Shield Management
    // ═══════════════════════════════════════════════════════════════════════

    // ═══════════════════════════════════════════════════════════════════════
    // Phase Management
    // ═══════════════════════════════════════════════════════════════════════

    /// Seconds since combat started at `timestamp` (0 before EnterCombat).
    pub fn combat_secs_at(&self, timestamp: NaiveDateTime) -> f32 {
        self.enter_combat_time
            .map(|start| (timestamp - start).num_milliseconds().max(0) as f32 / 1000.0)
            .unwrap_or(0.0)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Counter Management
    // ═══════════════════════════════════════════════════════════════════════

    // ═══════════════════════════════════════════════════════════════════════
    // Effect Stack Tracking
    // ═══════════════════════════════════════════════════════════════════════

    // ═══════════════════════════════════════════════════════════════════════
    // Timer Snapshot (for timer_time_remaining conditions)
    // ═══════════════════════════════════════════════════════════════════════

    // ═══════════════════════════════════════════════════════════════════════
    // Condition Evaluation
    // ═══════════════════════════════════════════════════════════════════════

    // ═══════════════════════════════════════════════════════════════════════
    // Combat Time
    // ═══════════════════════════════════════════════════════════════════════

    /// Compute the `combat_time_secs` value to store for a given event timestamp.
    ///
    /// Once combat has ended (either via kill-target death, victory trigger, wipe, or
    /// timeout), the value is capped at `effective_end_time()` so that grace-period
    /// events accumulated after the exit do not inflate `MAX(combat_time_secs)` beyond
    /// the actual encounter end.  Without this cap the query layer derives an inflated
    /// duration (e.g. 6:21 instead of 6:17), skewing DPS/HPS denominators and the
    /// timeline scrubber end position.
    ///
    /// While combat is still active (`effective_end_time()` is `None`) the raw elapsed
    /// time is returned unchanged.
    ///
    /// Returns `None` when combat has not yet started (`enter_combat_time` is unset).
    pub fn compute_combat_time_secs(&self, event_timestamp: NaiveDateTime) -> Option<f32> {
        self.enter_combat_time.map(|start| {
            // Cap at the effective end time when set so grace-period events don't
            // extend the duration seen by the query layer.
            let effective_ts = self
                .effective_end_time()
                .map(|end| event_timestamp.min(end))
                .unwrap_or(event_timestamp);
            (effective_ts - start).num_milliseconds() as f32 / 1000.0
        })
    }

    /// Update combat time and return (old_time, new_time) for threshold checking
    pub fn update_combat_time(&mut self, current_timestamp: NaiveDateTime) -> (f32, f32) {
        let old_time = self.combat_time_secs;
        if let Some(start) = self.enter_combat_time {
            let duration = current_timestamp - start;
            self.combat_time_secs = duration.num_milliseconds() as f32 / 1000.0;
        }
        (old_time, self.combat_time_secs)
    }

    /// Get combat duration in seconds (truncated)
    pub fn duration_seconds(&self, current_time: Option<chrono::NaiveDateTime>) -> Option<i64> {
        Some(self.duration_ms(current_time)? / 1000)
    }

    /// Faction map for entity-filter matching: Some in PvP encounters,
    /// None in PvE (where friendly-player filters fall back to any player).
    pub fn pvp_faction_context(&self) -> Option<&super::PvpFactionMap> {
        self.is_pvp().then(|| self.pvp.factions.map())
    }

    /// Arc-shared faction map for FilterContext (held across cache borrows).
    pub fn pvp_faction_share(&self) -> Option<Arc<super::PvpFactionMap>> {
        self.is_pvp().then(|| self.pvp.factions.share())
    }

    /// Get the effective end time of the encounter.
    /// For victory-trigger encounters, this is when the victory trigger fired.
    /// Otherwise, it's the exit_combat_time, extended on dummy parses to the
    /// local player's last grace-window damage.
    pub fn effective_end_time(&self) -> Option<NaiveDateTime> {
        // Victory trigger time takes precedence (that's when the boss actually died)
        self.victory_triggered_at.or_else(|| {
            self.exit_combat_time
                .map(|exit| self.grace_damage_end.map_or(exit, |d| d.max(exit)))
        })
    }

    /// Training dummy fight: dummy definition active or a known dummy NPC present.
    fn is_training_dummy_fight(&self) -> bool {
        use crate::game_data::{ContentType, lookup_boss};
        self.active_boss_definition()
            .is_some_and(|def| def.area_type == crate::dsl::AreaType::TrainingDummy)
            || self
                .roster
                .npcs
                .values()
                .any(|npc| lookup_boss(npc.class_id).is_some_and(|i| i.content_type == ContentType::TrainingDummy))
    }

    /// Get combat duration in milliseconds
    ///
    /// For completed encounters, uses the effective end time.
    /// For in-progress encounters, uses the provided `current_time`
    /// (interpolated game time) instead of the system clock to avoid
    /// clock skew between SWTOR's timestamps and the OS clock.
    pub fn duration_ms(&self, current_time: Option<chrono::NaiveDateTime>) -> Option<i64> {
        use chrono::TimeDelta;

        let enter = self.enter_combat_time?;
        let terminal = self
            .effective_end_time()
            .or(current_time)
            .unwrap_or_else(|| chrono::offset::Local::now().naive_local());

        let mut duration = terminal.signed_duration_since(enter);

        // Handle midnight crossing
        if duration.num_milliseconds().is_negative() {
            duration = duration.checked_add(&TimeDelta::days(1))?;
        }

        Some(duration.num_milliseconds())
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Entity Filter Context Helpers
    // ═══════════════════════════════════════════════════════════════════════

    // ═══════════════════════════════════════════════════════════════════════
    // Entity State
    // ═══════════════════════════════════════════════════════════════════════

    /// A wipe after the victory trigger takes the victory back on bosses that opt in.
    pub fn revoke_victory_on_wipe(&mut self) {
        if self.roster.all_players_dead && self.victory_triggered && self.ident.wipe_revokes_victory() {
            self.victory_triggered = false;
            self.victory_triggered_at = None;
        }
    }

    /// Check if this encounter is likely a wipe.
    /// For boss encounters with kill targets: if any kill target is still alive, it's a wipe.
    /// Falls back to all_players_dead for encounters without kill targets.
    pub fn is_likely_wipe(&self) -> bool {
        // If all_players_dead is set, it's definitely a wipe
        if self.roster.all_players_dead {
            return true;
        }

        // For boss encounters with kill targets defined
        if let Some(def_idx) = self.active_boss_idx() {
            let def = &self.boss_definitions()[def_idx];
            let kill_target_ids: HashSet<i64> = def.kill_targets().flat_map(|e| e.ids.iter().copied()).collect();

            if !kill_target_ids.is_empty() {
                // Find all NPC instances that match kill target class IDs
                let kill_target_instances: Vec<_> = self
                    .roster
                    .npcs
                    .values()
                    .filter(|npc| kill_target_ids.contains(&npc.class_id))
                    .collect();

                // If we've seen kill targets and any are still alive, it's a wipe
                if !kill_target_instances.is_empty() {
                    // Consider a kill target dead if either:
                    // - is_dead flag is set (received death event), OR
                    // - current_hp <= 0 (handles game race condition where death event is never logged)
                    let all_kill_targets_dead = kill_target_instances
                        .iter()
                        .all(|npc| npc.is_dead || npc.current_hp <= 0);
                    return !all_kill_targets_dead;
                }
            }
        }

        // Fall back to all_players_dead for non-boss encounters
        false
    }

    pub fn is_active(&self) -> bool {
        matches!(self.state, EncounterState::InCombat | EncounterState::PostCombat { .. })
    }

    /// Credit an accumulated event's shield absorbs to the shields' casters
    pub fn credit_shielding(&mut self, credits: &[super::ShieldCredit]) {
        for c in credits {
            self.accumulated_data.entry(c.source_id).or_default().shielding_given += c.amount;
        }
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Metrics Accumulation
    // ═══════════════════════════════════════════════════════════════════════

    pub fn accumulate_data(&mut self, event: &CombatEvent, local_player_id: i64) {
        // Only accumulate metrics once combat has started. Pre-combat events
        // (before EnterCombat sets enter_combat_time) are intentionally dropped
        // so that healing, threat, taunts, etc. don't inflate encounter totals.
        if self.enter_combat_time.is_none() {
            return;
        }

        use crate::is_boss;

        let defense_type = event.details.defense_type_id;
        // Dummy parses end on the local player's last damage, even after ExitCombat
        // (Parsely's window). Grace activations before that damage count as actions.
        let after_exit = self.exit_combat_time.is_some_and(|t| event.timestamp > t);
        if after_exit
            && event.source_entity.log_id == local_player_id
            && event.details.dmg_amount > 0
            && event.source_entity.log_id != event.target_entity.log_id
            && self.is_training_dummy_fight()
        {
            self.grace_damage_end = Some(event.timestamp);
            for source_id in std::mem::take(&mut self.grace_actions) {
                self.accumulated_data.entry(source_id).or_default().actions += 1;
            }
        } else if after_exit && event.effect.effect_id == effect_id::ABILITYACTIVATE && self.is_training_dummy_fight() {
            self.grace_actions.push(event.source_entity.log_id);
        }

        let is_defense = matches!(
            defense_type,
            defense_type::MISS
                | defense_type::DODGE
                | defense_type::PARRY
                | defense_type::RESIST
                | defense_type::DEFLECT
        );

        // Source accumulation
        {
            let source = self.accumulated_data.entry(event.source_entity.log_id).or_default();

            if event.details.dmg_amount > 0 && event.source_entity.log_id != event.target_entity.log_id {
                source.damage_dealt += event.details.dmg_amount as i64;
                source.damage_dealt_effective += event.details.dmg_effective as i64;
                source.damage_hit_count += 1;
                if event.details.is_crit {
                    source.damage_crit_count += 1;
                    source.damage_crit_total += event.details.dmg_amount as i64;
                }
                if is_boss(event.target_entity.class_id) {
                    source.damge_dealt_boss += event.details.dmg_amount as i64;
                }
            }

            if event.details.heal_amount > 0 {
                source.healing_done += event.details.heal_amount as i64;
                source.healing_effective += event.details.heal_effective as i64;
                source.heal_count += 1;
                if event.details.is_crit {
                    source.heal_crit_count += 1;
                }
            }

            // Floored at 0, like the in-game threat table (cloak-outs, threat drops)
            source.threat_generated = (source.threat_generated + event.details.threat as f64).max(0.0);

            if event.effect.effect_id == effect_id::ABILITYACTIVATE
                && self.enter_combat_time.is_some_and(|t| event.timestamp >= t)
                && self.exit_combat_time.is_none_or(|t| t >= event.timestamp)
            {
                source.actions += 1;
                if crate::game_data::INTERRUPT_ABILITIES.contains(&event.action.action_id) {
                    source.interrupt_casts += 1;
                }
            }

            if event.effect.effect_id == effect_id::TAUNT {
                source.taunt_count += 1;
            }
        }

        // Target accumulation
        {
            let target = self.accumulated_data.entry(event.target_entity.log_id).or_default();

            // Count all incoming attacks (hits + full avoidances) for defense %.
            if is_defense || event.details.dmg_amount > 0 {
                target.attacks_received += 1;
            }
            if is_defense {
                target.defense_count += 1;
            }

            if event.details.dmg_amount > 0 {
                target.damage_received += event.details.dmg_amount as i64;
                target.damage_received_effective += event.details.dmg_effective as i64;
                target.damage_absorbed += event.details.dmg_absorbed as i64;
                // Only hits that land can proc a shield roll, so this is
                // the correct denominator for shield %.
                target.hits_received += 1;

                if defense_type == defense_type::SHIELD {
                    target.shield_roll_count += 1;
                    target.shield_roll_absorbed += event.details.dmg_absorbed as i64;
                }
            }

            if event.details.heal_amount > 0 {
                target.healing_received += event.details.heal_amount as i64;
                target.healing_received_effective += event.details.heal_effective as i64;
            }
        }

        // Target fallback for players without TargetSet coverage (enemy frames)
        if event.details.dmg_amount > 0
            && event.source_entity.log_id != event.target_entity.log_id
            && let Some(p) = self.roster.players.get_mut(&event.source_entity.log_id)
        {
            p.last_offensive_target_id = event.target_entity.log_id;
        }

        // Per-source incoming damage for the local player (Incoming Damage overlay)
        if event.details.dmg_amount > 0
            && event.target_entity.log_id == local_player_id
            && event.source_entity.log_id != local_player_id
        {
            self.incoming_damage
                .record(event.timestamp, event.source_entity.log_id, event.details.dmg_effective);
        }
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Line Number Tracking
    // ═══════════════════════════════════════════════════════════════════════

    /// Track an event's line number for per-encounter Parsely uploads.
    /// Sets first_event_line if not yet set, always updates last_event_line.
    #[inline]
    pub fn track_event_line(&mut self, line_number: u64) {
        if self.first_event_line.is_none() {
            self.first_event_line = Some(line_number);
        }
        self.last_event_line = Some(line_number);
    }

    /// Calculate per-entity DPS/HPS/etc. metrics.
    ///
    /// `current_time` is used as the duration fallback while combat is still active.
    /// Pass `interpolated_game_time()` from the live service path so the DPS/HPS
    /// denominator stays in sync with the overlay display timer (both game-clock
    /// anchored).  Pass `None` at finalization — `effective_end_time()` is already
    /// set by then and provides the correct frozen end timestamp.
    pub fn calculate_entity_metrics(
        &self,
        player_disciplines: &hashbrown::HashMap<i64, PlayerInfo>,
        current_time: Option<NaiveDateTime>,
    ) -> Option<Vec<super::metrics::EntityMetrics>> {
        use super::metrics::EntityMetrics;

        let duration_ms = self.duration_ms(current_time)?;
        if duration_ms <= 0 {
            return None;
        }

        let mut stats: Vec<EntityMetrics> = self
            .accumulated_data
            .iter()
            .filter_map(|(id, acc)| {
                let name = self.roster.get_entity_name(*id)?;
                let entity_type = self.roster.get_entity_type(*id)?;

                // Landed hits only. Parsely counts misses/dodges as hits (crits / attempts),
                // so its crit % is lower for off-hand classes, whose off-hand stays under 100% accuracy.
                let damage_crit_pct = if acc.damage_hit_count > 0 {
                    (acc.damage_crit_count as f32 / acc.damage_hit_count as f32) * 100.0
                } else {
                    0.0
                };
                let heal_crit_pct = if acc.heal_count > 0 {
                    (acc.heal_crit_count as f32 / acc.heal_count as f32) * 100.0
                } else {
                    0.0
                };
                let effective_heal_pct = if acc.healing_done > 0 {
                    (acc.healing_effective as f32 / acc.healing_done as f32) * 100.0
                } else {
                    0.0
                };
                let defense_pct = if acc.attacks_received > 0 {
                    (acc.defense_count as f32 / acc.attacks_received as f32) * 100.0
                } else {
                    0.0
                };
                let shield_pct = if acc.hits_received > 0 {
                    (acc.shield_roll_count as f32 / acc.hits_received as f32) * 100.0
                } else {
                    0.0
                };

                // Look up discipline info from session-level registry (source of truth)
                let (discipline, discipline_name, class_name) = if let Some(player) = player_disciplines.get(id) {
                    let disc = Discipline::from_guid(player.discipline_id);
                    let disc_name = if player.discipline_name.is_empty() {
                        None
                    } else {
                        Some(player.discipline_name.clone())
                    };
                    // Derive class_name from Discipline enum (English) for CSS matching
                    let cls_name = disc.map(|d| format!("{:?}", d.class()));
                    (disc, disc_name, cls_name)
                } else {
                    (None, None, None)
                };

                Some(EntityMetrics {
                    entity_id: *id,
                    entity_type,
                    name,
                    discipline,
                    discipline_name,
                    class_name,
                    // This pull's own values; the registry covers a player whose batch came before the pull
                    gear: self
                        .roster
                        .gear
                        .get(id)
                        .copied()
                        .or_else(|| player_disciplines.get(id).map(|p| p.gear))
                        .unwrap_or_default(),
                    total_damage: acc.damage_dealt,
                    total_damage_boss: acc.damge_dealt_boss,
                    total_damage_effective: acc.damage_dealt_effective,
                    dps: (acc.damage_dealt * 1000 / duration_ms) as i32,
                    edps: (acc.damage_dealt_effective * 1000 / duration_ms) as i32,
                    bossdps: (acc.damge_dealt_boss * 1000 / duration_ms) as i32,
                    damage_crit_pct,
                    crit_damage_pct: if acc.damage_dealt > 0 {
                        (acc.damage_crit_total as f64 / acc.damage_dealt as f64 * 100.0) as f32
                    } else {
                        0.0
                    },
                    total_healing: acc.healing_done + acc.shielding_given,
                    total_healing_effective: acc.healing_effective + acc.shielding_given,
                    hps: ((acc.healing_done + acc.shielding_given) * 1000 / duration_ms) as i32,
                    ehps: ((acc.healing_effective + acc.shielding_given) * 1000 / duration_ms) as i32,
                    heal_crit_pct,
                    effective_heal_pct,
                    abs: (acc.shielding_given * 1000 / duration_ms) as i32,
                    total_shielding: acc.shielding_given,
                    total_damage_taken: acc.damage_received,
                    total_damage_taken_effective: acc.damage_received_effective,
                    dtps: (acc.damage_received * 1000 / duration_ms) as i32,
                    edtps: (acc.damage_received_effective * 1000 / duration_ms) as i32,
                    htps: (acc.healing_received * 1000 / duration_ms) as i32,
                    ehtps: (acc.healing_received_effective * 1000 / duration_ms) as i32,
                    total_healing_received: acc.healing_received,
                    total_healing_received_effective: acc.healing_received_effective,
                    defense_pct,
                    shield_pct,
                    total_shield_absorbed: acc.shield_roll_absorbed,
                    taunt_count: acc.taunt_count,
                    apm: (acc.actions as f32 * 60000.0 / duration_ms as f32),
                    interrupt_casts: acc.interrupt_casts,
                    tps: (acc.threat_generated * 1000.0 / duration_ms as f64) as i32,
                    total_threat: acc.threat_generated as i64,
                })
            })
            .collect();

        stats.sort_by_key(|x| std::cmp::Reverse(x.dps));
        Some(stats)
    }
}
