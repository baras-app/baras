pub mod challenges;
pub mod history;
pub mod identification;
pub mod lifecycle;
pub mod matching;
pub mod mechanics;
pub mod metrics;
pub mod pvp;
pub mod revives;
pub mod roster;
pub mod shielding;
pub(crate) mod summarize;
pub mod summary;

use std::sync::Arc;

use crate::dsl::{AreaBosses, LoadedBoss};
use crate::game_data::{Discipline, PvpAreaKind};

pub use challenges::{ChallengeOccurrence, ChallengeTracker, ChallengeValue, LiveChallenge};
pub use identification::Identification;
pub use lifecycle::{FightState, Lifecycle};
pub(crate) use mechanics::MechanicsState;
pub use metrics::MetricsState;
pub use pvp::{PvpFaction, PvpFactionMap, PvpFactionTracker, PvpOutcome, PvpScore, PvpState};
pub use revives::ReviveTracker;
pub use roster::{ActiveShield, NpcHealth, NpcState, PlayerGear, PlayerInfo, PlayerState, Roster, Target};
pub use shielding::{AbsorbShield, ShieldCredit, ShieldTracker};

#[derive(Debug, Clone)]
pub struct Fight {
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

impl Fight {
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
        player.received_revive_immunity = false;
        player.is_dead = false;
        player.death_time = None;
        enc.roster.local_discipline = Discipline::from_guid(player.discipline_id);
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

    /// For log lines
    pub(crate) fn boss_or_trash(&self) -> &str {
        self.active_boss_definition().map_or("trash", |boss| boss.name.as_str())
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FightKind {
    #[default]
    OpenWorld,
    Operation,
    Flashpoint,
    Pvp,
    Dummy,
}
