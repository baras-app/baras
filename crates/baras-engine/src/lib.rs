//! Turns the combat log of Star Wars: The Old Republic into fights, bosses, timers and effects.
//!
//! [`Live`] follows the log the game is writing or plays an old one, [`Engine`] reads the events of a [`Log`]. Both have
//! no thread, no clock and no lock of their own, and hold no opinion on where a program keeps its files.

pub mod atomic_write;
pub mod check;
mod cue;
pub mod dsl;
pub mod effects;
mod engine;
pub mod facts;
pub mod fight;
pub mod game_data;
mod game_time;
pub mod live;
pub mod log;
mod name;
mod patch;
pub mod serde_defaults;
mod session;
mod shown_path;
mod signal;
pub mod talents;
pub mod timer_replay;
pub mod timers;

pub use baras_types::EventKind;
pub use cue::{AlertText, Cue, CueKind, CueSource, CueState};
pub use engine::{
    AreaLoader, AreaResume, AreaView, Checkpoint, ClosedFight, DefinitionsError, EffectStacks, Effects, Encounters,
    Engine, EventContext, FightView, Opening, PlayerView, PvpView, Run, RunTimer, SeenPhase, Settings, Status, Step,
    Talents, TimerScope, fights_of,
};
pub use game_time::GameTime;
pub use live::Live;
pub use log::{CombatEvent, Log};
pub use name::Name;
pub use shown_path::{ShownPath, shown};
pub use signal::{EntityRef, Party, Signal};

/// Of the BARAS release this engine is from
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Of what other programs read, files and messages: raised when a field is renamed, removed or changes meaning. A new
/// field does not raise it
pub const SCHEMA_VERSION: u32 = 1;

/// Raised when the same log and definitions give other numbers than before: read a log again when it changes
pub const RULES_VERSION: u32 = 1;

/// What BARAS's own crates need beyond the API above
#[cfg(feature = "internals")]
pub mod internals {
    pub use crate::dsl::version::refuse_newer;
    pub use crate::log::date::from_game_name;
}
