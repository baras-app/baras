//! Times are combat seconds

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReplayData {
    pub duration_secs: f32,
    pub entities: Vec<ReplayEntity>,
    #[serde(default)]
    pub activations: Vec<ReplayActivation>,
    pub casts: Vec<ReplayCast>,
    pub effects: Vec<ReplayEffect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayEntityKind {
    Player,
    Companion,
    Npc,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayEntity {
    /// Unique per NPC instance, so same-named adds stay apart
    pub id: i64,
    pub name: String,
    pub kind: ReplayEntityKind,
    pub class_id: i64,
    pub is_boss: bool,
    /// Meters from the center to the edge the game measures range to; 0 for players
    #[serde(default)]
    pub radius: f32,
    pub discipline_id: Option<i64>,
    pub class_icon: Option<String>,
    pub role_icon: Option<String>,
    /// None in PvE or when not yet known
    #[serde(default)]
    pub faction: Option<crate::PvpFaction>,
    pub track: ReplayTrack,
    /// None = target cleared
    pub targets: Vec<(f32, Option<i64>)>,
    pub dead: Vec<(f32, f32)>,
    /// Players only
    pub damage: Vec<u32>,
    /// Players only
    pub healing: Vec<u32>,
    /// Players only
    #[serde(default)]
    pub damage_taken: Vec<u32>,
    #[serde(default)]
    pub healing_taken: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReplayTrack {
    pub t: Vec<f32>,
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    pub z: Vec<f32>,
    pub facing: Vec<f32>,
    pub hp: Vec<i32>,
    pub max_hp: Vec<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayCast {
    pub entity_id: i64,
    pub ability_id: i64,
    pub name: String,
    pub start: f32,
    /// When the cast actually stopped, per the log
    pub end: f32,
    /// When it would finish at its base cast or channel time
    pub nominal_end: f32,
    pub is_channel: bool,
    pub interrupted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayEffect {
    pub target_id: i64,
    pub source_id: i64,
    pub effect_id: i64,
    pub ability_id: i64,
    pub name: String,
    pub start: f32,
    pub end: f32,
    pub is_debuff: bool,
    /// Empty when it never stacked
    #[serde(default)]
    pub stacks: Vec<(f32, u8)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayActivation {
    pub entity_id: i64,
    pub ability_id: i64,
    pub name: String,
    pub t: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReplayMaps {
    pub maps: Vec<crate::MapDefinition>,
    pub status: ReplayMapStatus,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayMapStatus {
    #[default]
    Loading,
    Ready,
    /// Images have to be downloaded and the user has not agreed to that yet
    NeedsConsent,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapPage {
    pub map: crate::MapDefinition,
    pub on_disk: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BossMapPages {
    pub pages: Vec<MapPage>,
    /// From the map repository's index, not the boss definition
    pub from_area: bool,
    /// The repository's index is on disk, so the area's pages are known
    pub has_index: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReplayTimers {
    pub timers: Vec<ReplayTimer>,
    pub alerts: Vec<ReplayAlert>,
    /// Phases entered and counter values changing, in the order they were evaluated
    #[serde(default)]
    pub state: Vec<ReplayStateChange>,
    #[serde(default)]
    pub cues: Vec<ReplayCue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub board: Vec<ReplayBoard>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardAbility {
    pub name: String,
    pub icon_ability_id: u64,
    /// The color of the boss timer cast by this ability, if one is
    pub color: Option<[u8; 4]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardRow {
    pub ability: BoardAbility,
    /// The boss's AI priority: the highest ready row goes when its current cast ends
    pub prio: i32,
    /// When its cooldown ends: fixed at its cast, never moves. None = not usable in this phase
    pub off_cooldown: Option<f32>,
    /// When the boss could pick it: also after a lockout (no-casts) window a cast put on
    pub free: Option<f32>,
    pub last: Option<f32>,
}

/// The boss's priority board as it stood from `t` (no rows: gone, the boss is dead)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReplayBoard {
    pub t: f32,
    /// The ability the boss is casting: (it, start, end of its hold)
    pub turn: Option<(BoardAbility, f32, f32)>,
    pub rows: Vec<BoardRow>,
    /// The next major cast, fixed when the boss started its cast
    pub next: Option<f32>,
    /// When the current cast was canceled: the countdown restarted there
    pub canceled_at: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayCue {
    pub t: f32,
    pub id: String,
}

/// A phase entered (`counter` false, `value` 0) or a counter taking a new value
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayStateChange {
    pub t: f32,
    pub counter: bool,
    pub id: String,
    pub value: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayTimer {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub start: f32,
    pub end: f32,
    /// Before `end` if canceled or restarted, after it while held as ready
    pub stop: f32,
    pub ended: ReplayTimerEnd,
    /// 0 = always
    pub show_at_secs: f32,
    pub color: [u8; 4],
    pub icon_ability_id: Option<u64>,
    /// The zero's history if the boss model moved it: (from when, `end`), the first from `start`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves: Vec<(f32, f32)>,
    /// A model-driven bar that held at zero as "~0" until the cast (`stop` past `end`)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub upcoming: bool,
    /// 0 = none
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_f32")]
    pub window_secs: f32,
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub model: bool,
    /// (from when, block id; 0 = none): same id at one time = equal-priority abilities ready together, a random pick
    /// decides
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ties: Vec<(f32, u8)>,
}

/// Further out the slots still regroup with every cast
pub const SLOT_SHOW_SECS: f32 = 10.0;

/// One boss GCD: the unit of a model-driven bar's window, drawn as one cell per GCD
pub const BOSS_GCD_SECS: f32 = 1.5;

impl ReplayTimer {
    pub fn end_at(&self, t: f32) -> f32 {
        self.moves
            .iter()
            .take_while(|(at, _)| *at <= t)
            .last()
            .map_or(self.end, |m| m.1)
    }

    pub fn tie_at(&self, t: f32) -> u8 {
        self.ties
            .iter()
            .take_while(|(at, _)| *at <= t)
            .last()
            .map_or(0, |s| s.1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReplayTimerEnd {
    /// Ran out, or was cleared after being held as ready
    #[default]
    Expired,
    Canceled,
    /// Started again while still running: the next run takes its place
    Restarted,
    /// The boss model found its ability can no longer come
    Removed,
}

impl ReplayTimerEnd {
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Canceled => Some("Canceled"),
            Self::Removed => Some("Not coming"),
            Self::Expired | Self::Restarted => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayAlert {
    pub t: f32,
    #[serde(default)]
    pub id: String,
    pub text: String,
    pub color: Option<[u8; 4]>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(end: f32, moves: Vec<(f32, f32)>) -> ReplayTimer {
        ReplayTimer {
            id: String::new(),
            name: String::new(),
            start: 0.0,
            end,
            stop: 40.0,
            ended: ReplayTimerEnd::Expired,
            show_at_secs: 0.0,
            color: [0; 4],
            icon_ability_id: None,
            moves,
            upcoming: false,
            window_secs: 0.0,
            model: false,
            ties: Vec::new(),
        }
    }

    #[test]
    fn end_at_follows_the_moves() {
        let timer = run(63.0, vec![(0.0, 61.5), (3.0, 63.5), (60.0, 63.0)]);
        assert_eq!(timer.end_at(1.0), 61.5);
        assert_eq!(timer.end_at(3.0), 63.5);
        assert_eq!(timer.end_at(62.0), 63.0);
        let fixed = ReplayTimer {
            moves: Vec::new(),
            ..timer
        };
        assert_eq!(fixed.end_at(1.0), 63.0);
    }
}
