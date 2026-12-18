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

use crate::dsl::LoadedBoss;
use crate::game_data::PvpAreaKind;

use super::challenges::ChallengeTracker;
use super::identification::Identification;
use super::lifecycle::Lifecycle;
use super::mechanics::MechanicsState;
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

    // ─── Lifecycle ──────────────────────────────────────────────────────────
    /// When the pull started and ended, and how
    pub lifecycle: Lifecycle,

    // ─── Roster ─────────────────────────────────────────────────────────────
    pub roster: Roster,

    /// Local player revive classification (battle rez, medcenter, out of combat)
    pub revives: ReviveTracker,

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

            lifecycle: Lifecycle::default(),
            roster: Roster::default(),
            mechanics: MechanicsState::default(),
            revives: ReviveTracker::default(),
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

    /// Faction map for entity-filter matching: Some in PvP encounters,
    /// None in PvE (where friendly-player filters fall back to any player).
    pub fn pvp_faction_context(&self) -> Option<&super::PvpFactionMap> {
        self.is_pvp().then(|| self.pvp.factions.map())
    }

    /// Arc-shared faction map for FilterContext (held across cache borrows).
    pub fn pvp_faction_share(&self) -> Option<Arc<super::PvpFactionMap>> {
        self.is_pvp().then(|| self.pvp.factions.share())
    }
}
