//! One pull: `CombatEncounter` composes one state struct per concern, each
//! in its own folder with the logic that drives it

pub mod challenges;
pub mod identification;
pub mod lifecycle;
pub mod mechanics;
pub mod metrics;
pub mod pvp;
pub mod revives;
pub mod roster;
pub mod shielding;
pub mod summary;

use std::sync::Arc;

use crate::dsl::LoadedBoss;
use crate::game_data::PvpAreaKind;

pub use challenges::{ChallengeOccurrence, ChallengeTracker, ChallengeValue};
pub use identification::Identification;
pub use lifecycle::{EncounterState, Lifecycle};
pub(crate) use mechanics::MechanicsState;
pub use metrics::MetricsState;
pub use pvp::{PvpFaction, PvpFactionMap, PvpFactionTracker, PvpOutcome, PvpScore, PvpState};
pub use revives::ReviveTracker;
pub use roster::{ActiveShield, OverlayHealthEntry, PlayerGear, PlayerInfo, Roster};
pub use shielding::{ShieldCredit, ShieldTracker};

#[derive(Debug, Clone)]
pub struct CombatEncounter {
    pub id: u64,
    /// Which fight this is: area, difficulty, definitions and the active boss
    pub ident: Identification,
    /// When the pull started and ended, and how
    pub lifecycle: Lifecycle,
    /// Players and NPCs seen, their health, targets, positions and deaths
    pub roster: Roster,
    /// Phase, counters, effect stacks and boss shields of the active definition
    pub mechanics: MechanicsState,
    /// Local player revive classification (battle rez, medcenter, out of combat)
    pub revives: ReviveTracker,
    pub pvp: PvpState,
    /// Per-entity damage, healing, threat and action totals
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

    /// Faction map for entity-filter matching: Some in PvP encounters,
    /// None in PvE (where friendly-player filters fall back to any player).
    pub fn pvp_faction_context(&self) -> Option<&PvpFactionMap> {
        self.is_pvp().then(|| self.pvp.factions.map())
    }

    /// Arc-shared faction map for FilterContext (held across cache borrows).
    pub fn pvp_faction_share(&self) -> Option<Arc<PvpFactionMap>> {
        self.is_pvp().then(|| self.pvp.factions.share())
    }
}

/// Classification of the phase/content type where an encounter occurred
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum PhaseType {
    #[default]
    OpenWorld,
    Raid,
    Flashpoint,
    PvP,
    DummyParse,
}
