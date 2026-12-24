//! What other programs read. Kept apart from the internal types it is converted from, so those can change
//! freely. docs/format.md documents it: a change here is a change there.

mod attribution;
mod challenge;
mod cut;
mod death;
mod fight;
mod live;
mod live_fight;
mod log;
mod log_date;
mod player;
mod signal;

pub use attribution::PullAttribution;
pub use challenge::{ChallengePlayer, ChallengeReport};
pub use cut::{PullLines, cut_pull, log_file_name};
pub use death::{DeathReport, KillingBlow};
pub use fight::{BossReport, FightKind, FightReport, FightResult, PhaseReport};
pub use live::{BarState, CueAction, CueSource, EntityRef, LiveCue, LiveEffect, LiveMessage, LiveTimer};
pub use live_fight::{
    LiveBoss, LiveChallenge, LiveChallengeWindow, LiveFight, LiveHpMarker, LiveIncomingDamage, LiveNpc,
    LivePlayerState, LivePvp, LiveShield, LiveTarget, PvpKind,
};
pub use log::{LogArea, LogPlayer, LogReport};
pub use log_date::{LogDate, LogDateError, log_started_at};
pub use player::{PlayerReport, Team};
pub use signal::{EntityKind, Signal, SignalConverter, SignalMessage};

/// Raised when a field is renamed, removed or changes meaning; a new field does not raise it
pub const SCHEMA_VERSION: u32 = 1;
