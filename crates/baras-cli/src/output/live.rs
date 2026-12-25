use baras_engine::Engine;
use baras_types::DisplayTarget;
use serde::{Deserialize, Serialize};

use super::{FightReport, LiveFight, SignalMessage};

/// One line of `baras-cli live`. Signals and cues are events; fight, timers and effects are the whole current state,
/// replacing the one sent before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LiveMessage {
    /// First of all, and before anything of each log after that
    Log {
        schema_version: u32,
        rules_version: u32,
        engine_version: String,
        /// None without encounters
        definitions_hash: Option<String>,
        /// None while there is no log, and when names are hidden: it can have one in it
        path: Option<String>,
        /// Whole seconds
        started: Option<String>,
    },
    /// Nothing changes it anymore
    FightEnded {
        fight: FightReport,
    },
    Problem {
        code: ProblemCode,
        text: String,
        /// Of `UnparsedLines`, all so far
        count: Option<u64>,
    },
    /// Nothing else was sent for a while
    Alive,
    /// Never has a `fight_id`: the end of the running fight is not known yet
    Signal {
        signal: SignalMessage,
    },
    Cue {
        cue: LiveCue,
    },
    /// None between fights
    Fight {
        fight: Option<LiveFight>,
    },
    /// None before the first one
    Run {
        run: Option<LiveRun>,
    },
    Timers {
        timers: Vec<LiveTimer>,
    },
    Effects {
        effects: Vec<LiveEffect>,
    },
}

/// What `baras-cli live --port` answers: the state the stream has given by now, with the seconds left as of now
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveState {
    /// UTC, in milliseconds
    pub sent_at: String,
    /// The `log` message of the log followed now
    pub log: Option<LiveMessage>,
    /// Still reading the lines the log had when it was opened
    pub catching_up: bool,
    /// None between fights
    pub fight: Option<LiveFight>,
    pub run: Option<LiveRun>,
    /// Also one that was in the log before it was opened
    pub last_fight: Option<FightReport>,
    pub timers: Vec<LiveTimer>,
    pub effects: Vec<LiveEffect>,
}

/// The clock of the operation, flashpoint or PvP match
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveRun {
    pub name: Option<String>,
    pub area_id: Option<i64>,
    pub difficulty_id: Option<i64>,
    pub start: String,
    /// Not while the group is outside either
    pub running: bool,
    /// When the message was sent: count up from here while it runs
    pub elapsed_secs: f32,
}

impl LiveRun {
    pub fn new(engine: &Engine) -> Option<Self> {
        let timer = engine.run_timer();
        let (area_id, difficulty_id) = timer.place().unzip();
        Some(Self {
            name: timer.name().map(str::to_string),
            area_id,
            difficulty_id: difficulty_id.filter(|id| *id != 0),
            start: timer.began_at()?.iso(),
            running: timer.is_running() && timer.left_at().is_none(),
            elapsed_secs: timer.elapsed_ms(timer.left_at().or(engine.now())?) as f32 / 1000.0,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemCode {
    LogUnreadable,
    LogGone,
    UnparsedLines,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityRef {
    pub id: i64,
    pub name: String,
}

impl From<baras_engine::EntityRef> for EntityRef {
    fn from(entity: baras_engine::EntityRef) -> Self {
        Self {
            id: entity.id,
            name: entity.name.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarState {
    Running,
    /// At zero, waiting for the cast
    Held,
    Canceled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveTimer {
    /// Definition id; with `target` it identifies the bar
    pub id: String,
    pub name: String,
    pub target: Option<EntityRef>,
    pub state: BarState,
    /// When the message was sent: count down from here
    pub remaining_secs: f32,
    pub total_secs: f32,
    /// RGBA
    pub color: [u8; 4],
    pub icon_ability_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveEffect {
    /// Definition id; with `source` and `target` it identifies the icon
    pub id: String,
    pub name: String,
    pub source: EntityRef,
    pub target: EntityRef,
    /// Cast by the player who logs
    pub is_mine: bool,
    pub stacks: u8,
    /// A cooldown that has run out and is still shown
    pub ready: bool,
    /// Where its definition wants it shown, by the names used there
    pub display_targets: Vec<DisplayTarget>,
    /// None = until the log removes it
    pub remaining_secs: Option<f32>,
    pub total_secs: Option<f32>,
    /// RGBA
    pub color: [u8; 4],
    pub icon_ability_id: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CueSource {
    Timer,
    Effect,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveCue {
    pub source: CueSource,
    /// Definition id of the timer or effect
    pub id: String,
    pub action: CueAction,
    /// Always filled in, for text to speech
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CueAction {
    Countdown {
        seconds: u8,
    },
    /// Without a file, speak the text
    Sound {
        file: Option<String>,
    },
    ShowText {
        color: Option<[u8; 4]>,
    },
}
