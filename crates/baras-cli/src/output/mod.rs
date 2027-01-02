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
mod one_fight;
mod player;
mod signal;

pub use attribution::FightAttribution;
pub use challenge::{ChallengePlayer, ChallengeReport};
pub use cut::{FightLines, cut_fight, log_file_name};
pub use death::DeathReport;
pub use fight::{FightReport, PhaseReport};
pub use folder::FolderReport;
pub use live::{
    BarState, CueAction, CueSource, EntityRef, LiveCue, LiveEffect, LiveMessage, LiveRun, LiveState, LiveTimer, Moment,
    ProblemCode,
};
pub use live_fight::LiveFight;
pub use log::{LogArea, LogPlayer, LogReport, RunReport};
pub use one_fight::{
    EffectCue, EffectEnd, EffectRun, FightEffects, FightHeader, FightTimers, StackChange, StateChange, TimerAlert,
    TimerCue, TimerEnd, TimerMove, TimerRun,
};
pub use player::{PlayerReport, Team};
pub use signal::{SignalConverter, SignalMessage};
