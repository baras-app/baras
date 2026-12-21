mod events;
pub mod faction;
mod outcome;
pub mod score;

pub(crate) use events::{record_pvp_death, track_pvp_medals};
pub use faction::{PvpFaction, PvpFactionMap, PvpFactionTracker, PvpOutcome};
pub(crate) use outcome::check_arena_round_outcome;
pub use score::PvpScore;

#[derive(Debug, Clone, Default)]
pub struct PvpState {
    pub factions: PvpFactionTracker,
    /// Set at the death that wipes a full team (None = round in progress or ended without a team wipe)
    pub arena_outcome: Option<PvpOutcome>,
    /// "Rebirth" fired: best-of-3 grouping
    pub match_end: bool,
    pub score: PvpScore,
}
