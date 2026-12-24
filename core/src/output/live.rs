use serde::{Deserialize, Serialize};

use super::{PlayerReport, SignalMessage};

/// One line of `baras-cli live`. Signals and cues are events; fight, timers and effects are the whole current state,
/// replacing the one sent before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LiveMessage {
    /// Never has a `pull`: the end of the running fight is not known yet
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
    Timers {
        timers: Vec<LiveTimer>,
    },
    Effects {
        effects: Vec<LiveEffect>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityRef {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveFight {
    pub encounter_id: u64,
    pub elapsed_secs: f32,
    pub boss_id: Option<String>,
    pub boss_name: Option<String>,
    pub phase: Option<String>,
    pub phase_name: Option<String>,
    pub bosses: Vec<LiveBoss>,
    pub players: Vec<PlayerReport>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveBoss {
    pub entity_id: i64,
    pub npc_id: i64,
    pub name: String,
    pub hp: i32,
    pub max_hp: i32,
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
