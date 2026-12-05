//! Replay tab: per-entity movement tracks plus cast and effect spans for one
//! encounter. Times are combat seconds.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReplayData {
    pub duration_secs: f32,
    pub entities: Vec<ReplayEntity>,
    /// Every ability use, timed or instant, in time order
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
    /// Log instance id: unique per NPC instance, so same-named adds stay apart
    pub id: i64,
    pub name: String,
    pub kind: ReplayEntityKind,
    pub class_id: i64,
    pub is_boss: bool,
    /// Metres from the centre to the edge the game measures range to; 0 for players
    #[serde(default)]
    pub radius: f32,
    pub discipline_id: Option<i64>,
    pub class_icon: Option<String>,
    pub role_icon: Option<String>,
    /// Side of a PvP match, relative to the local player; None in PvE or when not yet known
    #[serde(default)]
    pub faction: Option<crate::PvpFaction>,
    pub track: ReplayTrack,
    /// Target changes in time order; None = target cleared
    pub targets: Vec<(f32, Option<i64>)>,
    /// Intervals spent dead
    pub dead: Vec<(f32, f32)>,
    /// Damage dealt per whole second of combat (players only)
    pub damage: Vec<u32>,
    /// Effective healing done per whole second of combat (players only)
    pub healing: Vec<u32>,
    /// Damage and effective healing received per whole second of combat (players only)
    #[serde(default)]
    pub damage_taken: Vec<u32>,
    #[serde(default)]
    pub healing_taken: Vec<u32>,
}

/// Position, facing and health samples as parallel arrays, in time order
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
    /// Ability the effect comes from, for its icon
    pub ability_id: i64,
    pub name: String,
    pub start: f32,
    pub end: f32,
    pub is_debuff: bool,
    /// Stack count changes inside the window (time, stacks); empty when it never stacked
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

/// The maps of one fight and whether their images are on this machine
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReplayMaps {
    pub maps: Vec<crate::MapDefinition>,
    pub status: ReplayMapStatus,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayMapStatus {
    /// Not answered yet
    #[default]
    Loading,
    Ready,
    /// Images have to be downloaded and the user has not agreed to that yet
    NeedsConsent,
    /// The download failed
    Unavailable,
}

/// One page a boss's replay draws on, and whether its image is on this machine
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapPage {
    pub map: crate::MapDefinition,
    pub on_disk: bool,
}

/// The pages of a boss's replay: its own entries, else every page of its area
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BossMapPages {
    pub pages: Vec<MapPage>,
    /// From the map repository's index, not the boss definition
    pub from_area: bool,
    /// The repository's index is on disk, so the area's pages are known
    pub has_index: bool,
}

/// Encounter timers and alerts of one fight, replayed from its log lines
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReplayTimers {
    pub timers: Vec<ReplayTimer>,
    pub alerts: Vec<ReplayAlert>,
    /// Phases entered and counter values changing, in the order they were evaluated
    #[serde(default)]
    pub state: Vec<ReplayStateChange>,
    /// Replayed with "Smooth model-driven bars" on
    #[serde(default)]
    pub smoothed: bool,
}

/// A phase entered (`counter` false, `value` 0) or a counter taking a new value
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayStateChange {
    pub t: f32,
    pub counter: bool,
    pub id: String,
    pub value: u32,
}

/// One run of a timer, from its start (or restart) until it left the list
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayTimer {
    /// Definition id of the timer
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub start: f32,
    /// When the countdown reaches zero
    pub end: f32,
    /// When it left the list: before `end` if canceled or restarted, after it
    /// while it was held as ready
    pub stop: f32,
    pub ended: ReplayTimerEnd,
    /// Shown only once this little is left; 0 = always
    pub show_at_secs: f32,
    pub color: [u8; 4],
    pub icon_ability_id: Option<u64>,
    /// The zero's history if the boss model moved it: (from when, `end`), the first from `start`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves: Vec<(f32, f32)>,
    /// A model-driven bar that held at zero as "~0" until the cast (`stop` past `end`)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false_ref")]
    pub upcoming: bool,
    /// Width of the shaded "could land now" zone before the zero (0 = none)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_f32_ref")]
    pub window_secs: f32,
}

/// One boss GCD: the unit of a model-driven bar's window, drawn as one cell per GCD
pub const BOSS_GCD_SECS: f32 = 1.5;

/// Under this many seconds left a bar keeps its slot in a timer list
pub const SLOT_FREEZE_SECS: f32 = 10.0;

/// Order of bars in a timer list, from `(seconds since the bar entered its last 10s, seconds left)`:
/// bars in their last 10s first, in the order they entered (ties by time left), then the rest by time left
pub fn slot_order(a: (Option<f32>, f32), b: (Option<f32>, f32)) -> std::cmp::Ordering {
    use std::cmp::Ordering::{Greater, Less};
    match (a.0, b.0) {
        (Some(x), Some(y)) => y.total_cmp(&x).then(a.1.total_cmp(&b.1)),
        (Some(_), None) => Less,
        (None, Some(_)) => Greater,
        (None, None) => a.1.total_cmp(&b.1),
    }
}

impl ReplayTimer {
    /// When the bar entered the last 10s it is in at `t` (`None` while further out). A jump within
    /// the last 10s keeps the entry; a jump back out of them loses it
    pub fn near_since(&self, t: f32) -> Option<f32> {
        let fixed = [(self.start, self.end)];
        let segments = if self.moves.is_empty() {
            &fixed[..]
        } else {
            &self.moves[..]
        };
        let mut entered = None;
        for (i, &(from, zero)) in segments.iter().enumerate() {
            if from > t {
                break;
            }
            let until = segments.get(i + 1).map_or(t, |next| next.0.min(t));
            let near_from = from.max(zero - SLOT_FREEZE_SECS);
            entered = if near_from > until {
                None
            } else if near_from == from && entered.is_some() {
                entered
            } else {
                Some(near_from)
            };
        }
        entered
    }

    /// Where the zero stood at playback time `t`: the boss model moves it while the bar runs
    pub fn end_at(&self, t: f32) -> f32 {
        self.moves
            .iter()
            .take_while(|(at, _)| *at <= t)
            .last()
            .map_or(self.end, |m| m.1)
    }
}

/// Why a timer left the list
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
    /// What the Replay tab writes beside a timer that left before its zero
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
        }
    }

    #[test]
    fn near_since_from_moves() {
        let jumped_in = run(19.0, vec![(0.0, 30.0), (15.0, 19.0)]);
        assert_eq!(jumped_in.near_since(16.0), Some(15.0));
        let fixed = run(30.0, Vec::new());
        assert_eq!(fixed.near_since(21.0), Some(20.0));
        assert_eq!(fixed.near_since(19.0), None);
        let jumped_out = run(25.0, vec![(0.0, 18.0), (9.0, 25.0)]);
        assert_eq!(jumped_out.near_since(10.0), None);
        assert_eq!(jumped_out.near_since(16.0), Some(15.0));
        let jump_inside = run(14.0, vec![(0.0, 18.0), (11.0, 14.0)]);
        assert_eq!(
            jump_inside.near_since(12.0),
            Some(8.0),
            "a jump inside the near zone keeps the slot"
        );
    }

    #[test]
    fn slot_order_cases() {
        use std::cmp::Ordering::*;
        assert_eq!(
            slot_order((Some(5.0), 1.0), (Some(2.0), 0.5)),
            Less,
            "entered earlier stays above"
        );
        assert_eq!(
            slot_order((None, 3.0), (Some(0.0), 9.0)),
            Greater,
            "near bars above far ones"
        );
        assert_eq!(slot_order((None, 3.0), (None, 9.0)), Less);
        assert_eq!(
            slot_order((Some(1.0), 3.0), (Some(1.0), 2.0)),
            Greater,
            "same entry: by time left"
        );
    }

    #[test]
    fn end_at_follows_the_moves() {
        let timer = ReplayTimer {
            id: String::new(),
            name: String::new(),
            start: 0.0,
            end: 63.0,
            stop: 63.0,
            ended: ReplayTimerEnd::Expired,
            show_at_secs: 0.0,
            color: [0; 4],
            icon_ability_id: None,
            moves: vec![(0.0, 61.5), (3.0, 63.5), (60.0, 63.0)],
            upcoming: false,
            window_secs: 0.0,
        };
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
