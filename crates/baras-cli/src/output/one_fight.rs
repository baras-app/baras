use baras_engine::fight::summary::FinishedFight;
use baras_engine::{RULES_VERSION, SCHEMA_VERSION, VERSION};
use baras_types::DisplayTarget;
use serde::{Deserialize, Serialize};

use super::{EntityRef, LiveCue};

/// Which fight, and what read it. Every `…_secs` beside it is in seconds into the fight
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FightHeader {
    pub schema_version: u32,
    pub engine_version: String,
    pub rules_version: u32,
    pub fight_id: u64,
    pub name: String,
    /// Whole seconds
    pub start: String,
    pub duration_secs: f32,
}

impl From<&FinishedFight> for FightHeader {
    fn from(fight: &FinishedFight) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            engine_version: VERSION.to_string(),
            rules_version: RULES_VERSION,
            fight_id: fight.fight_id,
            name: fight.name.clone(),
            start: fight.started_at.whole_second().iso(),
            duration_secs: fight.duration_ms as f32 / 1000.0,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Timers
// ═══════════════════════════════════════════════════════════════════════════

/// What `baras-cli timers` prints: every boss timer of the fight, whoever it is shown to
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FightTimers {
    #[serde(flatten)]
    pub fight: FightHeader,
    /// Each time a bar ran, by start
    pub timers: Vec<TimerRun>,
    pub alerts: Vec<TimerAlert>,
    /// When each timer's sound is due, as if every sound were on
    pub cues: Vec<TimerCue>,
    /// Phases entered and counters changing, in the order the engine saw them
    pub changes: Vec<StateChange>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimerRun {
    pub id: String,
    pub name: String,
    pub start_secs: f32,
    /// Where its zero was when it left
    pub end_secs: f32,
    /// When it left: before `end_secs` if canceled or restarted, after it while it waited at zero
    pub stop_secs: f32,
    pub ended: TimerEnd,
    /// The bar is shown for its last seconds only. 0 = all of it
    pub show_at_secs: f32,
    /// Follows a boss model: its zero can move
    pub dynamic: bool,
    /// Each time the zero moved, the first from `start_secs`. Empty for a bar that never moved
    pub moves: Vec<TimerMove>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TimerMove {
    pub at_secs: f32,
    pub end_secs: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerEnd {
    /// Ran out, or was cleared after waiting at zero
    Expired,
    Canceled,
    /// Started again while it ran: the next run takes its place
    Restarted,
    /// The boss model found its ability can no longer come
    Removed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimerAlert {
    pub at_secs: f32,
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimerCue {
    pub at_secs: f32,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StateChange {
    Phase { at_secs: f32, id: String },
    Counter { at_secs: f32, id: String, value: u32 },
}

// ═══════════════════════════════════════════════════════════════════════════
// Effects
// ═══════════════════════════════════════════════════════════════════════════

/// What `baras-cli effects` prints: every tracked effect that was on during the fight
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FightEffects {
    #[serde(flatten)]
    pub fight: FightHeader,
    /// One for each time an effect was on somebody, by start
    pub effects: Vec<EffectRun>,
    /// Sounds, countdowns and alert texts, by time
    pub cues: Vec<EffectCue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectCue {
    pub at_secs: f32,
    #[serde(flatten)]
    pub cue: LiveCue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectRun {
    /// Definition id
    pub id: String,
    pub name: String,
    pub source: EntityRef,
    pub target: EntityRef,
    /// Cast by the player who logs
    pub is_mine: bool,
    /// Where its definition wants it shown, by the names used there
    pub display_targets: Vec<DisplayTarget>,
    /// Below 0 for one that was on before the fight
    pub start_secs: f32,
    /// None = still on when the fight ended
    pub end_secs: Option<f32>,
    pub ended: Option<EffectEnd>,
    /// Its length as last set. None = until the log removes it
    pub total_secs: Option<f32>,
    /// When it started, or when the fight did
    pub stacks: u8,
    pub stack_changes: Vec<StackChange>,
    /// Each time its end was moved
    pub refreshed_secs: Vec<f32>,
    /// A cooldown: when it was up again
    pub ready_secs: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectEnd {
    /// Its time was up
    RanOut,
    /// Gone before its time: removed in the log, or its holder died or left
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StackChange {
    pub at_secs: f32,
    pub stacks: u8,
}
