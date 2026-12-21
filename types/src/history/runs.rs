//! Split after the final boss dies; derived at query time, only the user's tags and note are stored (`RunMeta`)

use serde::{Deserialize, Serialize};

use super::{PullRow, Totals};

/// Local timestamp taken at face value, like `PullRow::start_ms`; civil-from-days, no calendar crate
pub fn iso_to_ms(iso: &str) -> Option<i64> {
    let (date, time) = iso.split_once('T')?;
    let mut d = date.split('-').map(|s| s.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':').map(|s| s.parse::<i64>().ok());
    let (h, mi, s) = (t.next()??, t.next()??, t.next()??);
    // Howard Hinnant's days_from_civil
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 86_400) + h * 3600 + mi * 60 + s) * 1000)
}

/// One per area visit, recorded with the pulls so timed runs survive a re-parse
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimerStart {
    pub area_id: i64,
    pub difficulty_id: i64,
    /// Local time
    pub time: String,
}

/// NPC log ids are `<server process><9-digit spawn counter>`
pub const NPC_COUNTER_SPAN: i64 = 1_000_000_000;

/// An `AreaEntered` carrying a difficulty, with NPC-id evidence of which server instance it was
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct InstanceVisit {
    pub area_id: i64,
    pub difficulty_id: i64,
    /// Local time
    pub entered: String,
    /// Enough to replay the entry for a later log that starts without one
    #[serde(default)]
    pub area_name: String,
    #[serde(default)]
    pub difficulty: String,
    #[serde(default)]
    pub server: String,
    /// `npc id / NPC_COUNTER_SPAN`; 0 until an NPC is seen. A different prefix is a different instance; the same is no
    /// proof
    #[serde(default)]
    pub prefix: i64,
    /// The counter only climbs within a process: an id at or below an earlier visit's `max_ctr` existed before it ended
    #[serde(default)]
    pub min_ctr: i64,
    #[serde(default)]
    pub max_ctr: i64,
    /// Local time: the next area entry, else the last combat end. Empty in older history
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub left: String,
    /// The same class dying again in a later visit can mean a reset (see `InstanceLineage`)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trash: Vec<i64>,
    /// A killed boss never comes back, so one dying again later means a reset
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bosses: Vec<i64>,
}

impl InstanceVisit {
    /// Ids from another process (never seen inside an instance) are ignored
    pub fn observe_npc(&mut self, log_id: i64) {
        let (prefix, ctr) = (log_id / NPC_COUNTER_SPAN, log_id % NPC_COUNTER_SPAN);
        if self.prefix == 0 {
            (self.prefix, self.min_ctr, self.max_ctr) = (prefix, ctr, ctr);
        } else if self.prefix == prefix {
            self.min_ctr = self.min_ctr.min(ctr);
            self.max_ctr = self.max_ctr.max(ctr);
        }
    }
}

/// 0 and empty for open world, and for the first of the two entry lines an instance logs
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AreaSeen {
    pub area_id: i64,
    pub area_name: String,
    #[serde(default)]
    pub difficulty_id: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub difficulty: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LogContinuity {
    /// The game resumed logging after a crash or disconnect
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mid_start: bool,
    /// Filename of the log whose area and player this one resumed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resumed_from: Option<String>,
    /// Non-instanced area the log ended in, with NPC ids seen; None inside an instance (last of `visits`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roaming: Option<InstanceVisit>,
}

/// Keyed like a pull by `filename#start_ms` of the run's first pull
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RunMeta {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Left out of Raid Summaries (its pulls stay in the statistics)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

impl RunMeta {
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty() && self.note.is_empty() && !self.hidden
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RunTimer {
    pub started: String,
    /// No start region was crossed (or recorded); the clock runs from the first pull
    pub from_first_pull: bool,
    /// At the final-boss kill, else the last pull's end
    pub elapsed_secs: i64,
    /// None when the area has no timed run
    pub limit_secs: Option<u32>,
    /// None when there is no limit
    pub achieved: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RunSummary {
    pub filename: String,
    /// Only when the file still exists on disk
    pub path: Option<String>,
    /// Compressed in the archive; restoring brings the path back
    #[serde(default)]
    pub archived: bool,
    /// `start_ms` of the first pull: the run's stable key
    pub start_ms: i64,
    pub character: String,
    pub discipline: Option<String>,
    pub discipline_icon: Option<String>,
    /// "Tank" | "Healer" | "Dps"
    #[serde(default)]
    pub role: Option<String>,
    pub role_icon: Option<String>,
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub game_version: String,
    /// Area display name (definition name when known, else the log's area name)
    pub operation: String,
    pub area_id: i64,
    #[serde(default)]
    pub is_flashpoint: bool,
    /// Uprising area (a flashpoint by content kind)
    #[serde(default)]
    pub is_uprising: bool,
    /// Difficulty as logged, e.g. "8 Player Master"
    pub difficulty: String,
    /// "Story" | "Veteran" | "Master" | ""
    pub tier: String,
    pub group_size: u8,
    /// ISO 8601 first pull start / last pull end
    pub started: String,
    pub ended: String,
    pub pulls: u32,
    pub kills: u32,
    /// Bosses in the definition for this difficulty; 0 when the area is unknown
    pub bosses_total: u32,
    /// Operations: every required boss killed. Flashpoints: final boss killed
    pub cleared: bool,
    pub deaths: u32,
    pub my_deaths: u32,
    /// Seconds in boss combat / from first pull start to last pull end
    pub pull_secs: i64,
    pub span_secs: i64,
    /// None when the history predates visit exits
    #[serde(default)]
    pub instance_secs: Option<i64>,
    pub timer: RunTimer,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub note: String,
    /// The user hid this run (see `RunMeta::hidden`)
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunLink {
    pub encounter_id: u64,
    /// The run's key: `RunSummary::filename` and `start_ms`
    pub filename: String,
    pub start_ms: i64,
    pub is_flashpoint: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RunList {
    pub runs: Vec<RunSummary>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunBoss {
    pub name: String,
    pub pulls: u32,
    pub killed: bool,
    /// ISO 8601 kill time and seconds since the run started
    pub kill_time: Option<String>,
    pub kill_secs: Option<i64>,
    /// Best wipe: lowest boss HP % and furthest phase
    pub best_hp_pct: Option<f32>,
    pub phase: Option<String>,
    pub deaths: u32,
    pub skipped: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunPlayer {
    pub name: String,
    /// Every discipline played in the run, in order of first appearance
    pub specs: Vec<PlayerSpec>,
    /// Item rating at their latest boss pull of the run (8.0+)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_rating: Option<u16>,
    pub pulls: u32,
    pub trash_fights: u32,
    pub deaths_boss: u32,
    pub deaths_trash: u32,
    /// Deaths that were the first of their boss pull
    pub first_deaths: u32,
    pub boss: Totals,
    pub trash: Totals,
    pub combat_secs: i64,
    /// Deaths per boss, aligned with `RunDetail::bosses`
    pub deaths_by_boss: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrashFight {
    pub start_ms: i64,
    pub secs: i64,
    pub deaths: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerSpec {
    pub discipline: String,
    pub discipline_icon: String,
    pub role_icon: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunDetail {
    pub run: RunSummary,
    pub bosses: Vec<RunBoss>,
    pub players: Vec<RunPlayer>,
    pub pulls: Vec<PullRow>,
    /// Who died first in each pull, aligned with `pulls`
    #[serde(default)]
    pub first_deaths: Vec<Option<String>>,
    /// Their item rating on that pull, aligned with `first_deaths` (8.0+)
    #[serde(default)]
    pub first_death_ratings: Vec<Option<u16>>,
    #[serde(default)]
    pub trash: Vec<TrashFight>,
    /// First instance entry, or the previous run's final kill
    #[serde(default)]
    pub entered_ms: Option<i64>,
}

/// Difficulty tiers `difficulty_parts` returns, easiest first
pub const TIERS: [&str; 3] = ["Story", "Veteran", "Master"];

/// `("Master", 8)` from `"8 Player Master"`. Tier words cover the English,
/// German and French clients; anything else reads as `("", size)`.
pub fn difficulty_parts(difficulty: &str) -> (&'static str, u8) {
    let size = difficulty
        .split(|c: char| !c.is_ascii_digit())
        .find_map(|t| t.parse().ok())
        .unwrap_or(0);
    let lower = difficulty.to_lowercase();
    let tier = if ["master", "meister", "maître"].iter().any(|w| lower.contains(w)) {
        "Master"
    } else if ["veteran", "vétéran"].iter().any(|w| lower.contains(w)) {
        "Veteran"
    } else if ["story", "geschichte", "histoire"].iter().any(|w| lower.contains(w)) {
        "Story"
    } else {
        ""
    };
    (tier, size)
}

/// `"Master 8"` from `"8 Player Master"`: the label the overlays use. A
/// difficulty in an unrecognized language is returned as logged.
pub fn short_difficulty(difficulty: &str) -> String {
    match difficulty_parts(difficulty) {
        ("", _) => difficulty.to_string(),
        (tier, 0) => tier.to_string(),
        (tier, size) => format!("{tier} {size}"),
    }
}
