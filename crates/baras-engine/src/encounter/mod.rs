pub mod challenges;
pub mod identification;
pub mod lifecycle;
pub mod matching;
pub mod mechanics;
pub mod metrics;
pub mod pvp;
pub mod revives;
pub mod roster;
pub mod shielding;
pub mod summary;

use std::sync::Arc;

use crate::dsl::{AreaBosses, LoadedBoss};
use crate::game_data::PvpAreaKind;

pub use challenges::{ChallengeOccurrence, ChallengeTracker, ChallengeValue, LiveChallenge};
pub use identification::Identification;
pub use lifecycle::{EncounterState, Lifecycle};
pub(crate) use mechanics::MechanicsState;
pub use metrics::MetricsState;
pub use pvp::{PvpFaction, PvpFactionMap, PvpFactionTracker, PvpOutcome, PvpScore, PvpState};
pub use revives::ReviveTracker;
pub use roster::{ActiveShield, NpcState, OverlayHealthEntry, PlayerGear, PlayerInfo, PlayerState, Roster, Target};
pub use shielding::{AbsorbShield, ShieldCredit, ShieldTracker};

#[derive(Debug, Clone)]
pub struct CombatEncounter {
    pub id: u64,
    pub ident: Identification,
    pub lifecycle: Lifecycle,
    pub roster: Roster,
    pub mechanics: MechanicsState,
    pub revives: ReviveTracker,
    pub pvp: PvpState,
    pub metrics: MetricsState,
    pub challenges: ChallengeTracker,
}

impl CombatEncounter {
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

    pub fn with_player(id: u64, mut player: PlayerInfo) -> Self {
        let mut enc = Self::new(id);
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

    pub fn boss_definitions_arc(&self) -> Arc<AreaBosses> {
        self.ident.boss_definitions_arc()
    }

    pub fn is_boss_npc(&self, npc_id: i64) -> bool {
        self.ident.is_boss_npc(npc_id)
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

    /// None in PvE, where friendly-player filters fall back to any player.
    pub fn pvp_faction_context(&self) -> Option<&PvpFactionMap> {
        self.is_pvp().then(|| self.pvp.factions.map())
    }

    /// Arc-shared for FilterContext (held across cache borrows)
    pub fn pvp_faction_share(&self) -> Option<Arc<PvpFactionMap>> {
        self.is_pvp().then(|| self.pvp.factions.share())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum PhaseType {
    #[default]
    OpenWorld,
    Raid,
    Flashpoint,
    PvP,
    DummyParse,
}
