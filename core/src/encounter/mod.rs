pub mod challenges;
pub mod combat;
pub mod identification;
pub mod mechanics;
pub mod metrics;
pub mod pvp;
pub mod revives;
pub mod roster;
pub mod shielding;
pub mod summary;

pub use challenges::{ChallengeOccurrence, ChallengeTracker, ChallengeValue};
pub use combat::CombatEncounter;
pub use pvp::{PvpFaction, PvpFactionMap, PvpFactionTracker, PvpOutcome, PvpScore, PvpState};
pub use roster::{ActiveShield, OverlayHealthEntry, PlayerGear, Roster};
pub use shielding::{ShieldCredit, ShieldTracker};

use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum EncounterState {
    #[default]
    NotStarted,
    InCombat,
    PostCombat {
        exit_time: NaiveDateTime,
    },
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
