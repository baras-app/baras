//! What other programs read. Kept apart from the internal types it is converted from, so those can change
//! freely. FORMAT.md documents it: a change here is a change there.

mod attribution;
mod challenge;
mod death;
mod fight;
mod live;
mod log;
mod player;
mod signal;

pub use attribution::PullAttribution;
pub use challenge::{ChallengePlayer, ChallengeReport};
pub use death::{DeathReport, KillingBlow};
pub use fight::{BossReport, FightKind, FightReport, FightResult, PhaseReport};
pub use live::{
    BarState, CueAction, CueSource, EntityRef, LiveBoss, LiveCue, LiveEffect, LiveFight, LiveMessage, LiveTimer,
};
pub use log::{LogArea, LogPlayer, LogReport};
pub use player::{PlayerReport, Team};
pub use signal::{EntityKind, Signal, SignalConverter, SignalMessage};

/// Raised when a field is renamed, removed or changes meaning; a new field does not raise it
pub const SCHEMA_VERSION: u32 = 1;
