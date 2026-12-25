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
mod pull;
mod signal;

pub use attribution::PullAttribution;
pub use challenge::{ChallengePlayer, ChallengeReport};
pub use cut::{PullLines, cut_pull, log_file_name};
pub use death::DeathReport;
pub use fight::{FightKind, FightReport, PhaseReport};
pub use folder::FolderReport;
pub use live::{
    BarState, CueAction, CueSource, EntityRef, LiveCue, LiveEffect, LiveMessage, LiveState, LiveTimer, ProblemCode,
};
pub use live_fight::LiveFight;
pub use log::{LogArea, LogPlayer, LogReport};
pub use player::{PlayerReport, Team};
pub use pull::{
    EffectEnd, EffectRun, PullEffects, PullHeader, PullTimers, StackChange, StateChange, TimerAlert, TimerCue,
    TimerEnd, TimerMove, TimerRun,
};
pub use signal::{SignalConverter, SignalMessage};
