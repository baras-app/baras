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
use hashbrown::HashSet;

use crate::dsl::LoadedBoss;
use crate::game_data::PvpAreaKind;

use super::EncounterState;
use super::challenges::ChallengeTracker;
use super::identification::Identification;
use super::mechanics::{self, MechanicsState};
use super::metrics::MetricsState;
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

    // ─── PvP ────────────────────────────────────────────────────────────────
    pub pvp: PvpState,

    // ─── Metrics ────────────────────────────────────────────────────────────
    pub metrics: MetricsState,
    /// Challenge metrics for boss encounters
    pub challenges: ChallengeTracker,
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
            pvp: PvpState::default(),

            metrics: MetricsState::default(),
            challenges: ChallengeTracker::new(),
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
}
