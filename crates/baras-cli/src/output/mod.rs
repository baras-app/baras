//! What other programs read. Kept apart from the internal types it is converted from, so those can change
//! freely. docs/format.md documents it: a change here is a change there.

mod attribution;
mod challenge;
mod cut;
mod death;
mod fight;
mod folder;
mod live;
mod live_fight;
mod log;
mod player;
mod signal;

pub use attribution::PullAttribution;
pub use challenge::{ChallengePlayer, ChallengeReport};
pub use cut::{PullLines, cut_pull, log_file_name};
pub use death::DeathReport;
pub use fight::{FightKind, FightReport, PhaseReport};
pub use folder::FolderReport;
pub use live::{BarState, CueAction, CueSource, EntityRef, LiveCue, LiveEffect, LiveMessage, LiveTimer, ProblemCode};
pub use live_fight::LiveFight;
pub use log::{LogArea, LogPlayer, LogReport};
pub use player::{PlayerReport, Team};
pub use signal::{SignalConverter, SignalMessage};

/// Raised when a field is renamed, removed or changes meaning; a new field does not raise it
pub const SCHEMA_VERSION: u32 = 1;

/// Of the release
pub const ENGINE_VERSION: &str = env!("BARAS_VERSION");
