//! Operation runs: the pulls of one log in one area at one difficulty, split
//! after the final boss dies. Derived from recorded pulls at query time;
//! only the user's tags and note are stored (see `RunMeta`).

use serde::{Deserialize, Serialize};

use super::{PullRow, Totals};

/// Milliseconds for a `%Y-%m-%dT%H:%M:%S` local timestamp taken at face value
/// (the convention `PullRow::start_ms` uses). No calendar crate: days since
/// the epoch via the civil-from-days inverse.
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

/// A player crossed the area's `[area.timer_start]` region. One per area
/// visit, recorded with the log's pulls so timed runs survive a re-parse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimerStart {
    pub area_id: i64,
    pub difficulty_id: i64,
    /// ISO 8601 local time
    pub time: String,
}

/// NPC log ids are `<server process><9-digit spawn counter>`
pub const NPC_COUNTER_SPAN: i64 = 1_000_000_000;

/// One stay in an instanced area (an `AreaEntered` carrying a difficulty),
/// with what its NPC ids say about which server instance it was. Recorded
/// with the log's pulls; runs are stitched from these at query time.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct InstanceVisit {
    pub area_id: i64,
    pub difficulty_id: i64,
    /// ISO 8601 local time
    pub entered: String,
    /// Area, difficulty and server as logged, enough to replay the entry
    /// for a later log that starts without one
    #[serde(default)]
    pub area_name: String,
    #[serde(default)]
    pub difficulty: String,
    #[serde(default)]
    pub server: String,
    /// Server process hosting the instance (`npc id / NPC_COUNTER_SPAN`);
    /// 0 until an NPC is seen. A different prefix is a different instance,
    /// the same prefix is not proof of the same one.
    #[serde(default)]
    pub prefix: i64,
    /// Lowest and highest spawn counter seen. The counter only climbs within
    /// a process, so an id at or below an earlier visit's `max_ctr` existed
    /// before that visit ended.
    #[serde(default)]
    pub min_ctr: i64,
    #[serde(default)]
    pub max_ctr: i64,
    /// ISO 8601 local time the instance was left: the next area entry, else
    /// the log's last combat end. Empty in history written before it existed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub left: String,
    /// Class ids of NPCs killed outside boss encounters. The same class
    /// dying again in a later visit can mean a reset (see `InstanceLineage`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trash: Vec<i64>,
    /// Class ids of the NPCs of killed bosses. A killed boss never comes
    /// back, so one dying again in a later visit means a reset.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bosses: Vec<i64>,
}

impl InstanceVisit {
    /// Fold one NPC log id into the visit. Ids from another process (never
    /// observed inside an instance) are ignored.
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

/// One distinct `AreaEntered` of a log: the area and the difficulty it was
/// entered at (0 and empty for open world, and for the first of the two
/// entry lines an instance logs).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AreaSeen {
    pub area_id: i64,
    pub area_name: String,
    #[serde(default)]
    pub difficulty_id: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub difficulty: String,
}

/// How a log relates to the one before it, and where it left off for the
/// one after it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LogContinuity {
    /// Started without an `AreaEntered` line: the game resumed logging after
    /// a crash or disconnect
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mid_start: bool,
    /// Filename of the log whose area and player this one resumed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resumed_from: Option<String>,
    /// The area the log ended in when that is not an instanced visit (open
    /// world, fleet, stronghold), with the NPC ids seen there. None while
    /// inside an instance: the last of `visits` is then where it ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roaming: Option<InstanceVisit>,
}

/// User-owned per-run metadata, keyed like a pull by `filename#start_ms` of
/// the run's first pull.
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

/// Timed-run clock for one run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RunTimer {
    /// ISO 8601 start of the clock
    pub started: String,
    /// No start region was crossed (or recorded); the clock runs from the first pull
    pub from_first_pull: bool,
    /// Clock at the final-boss kill, or at the last pull's end while the run
    /// is not cleared
    pub elapsed_secs: i64,
    /// Achievement limit from the area definition; None when the area has no
    /// timed run
    pub limit_secs: Option<u32>,
    /// Full clear within the limit; None when there is no limit
    pub achieved: Option<bool>,
}

/// One run as listed in the rail.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RunSummary {
    pub filename: String,
    /// Log path, present only when the file still exists on disk
    pub path: Option<String>,
    /// No path because the log is compressed in the archive; restoring it
    /// brings the path back
    #[serde(default)]
    pub archived: bool,
    /// `start_ms` of the first pull: the run's stable key
    pub start_ms: i64,
    pub character: String,
    /// Logging character's discipline on this run, with icon names
    pub discipline: Option<String>,
    pub discipline_icon: Option<String>,
    /// "Tank" | "Healer" | "Dps"
    #[serde(default)]
    pub role: Option<String>,
    pub role_icon: Option<String>,
    /// Server display name and patch live at the time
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
    /// Logging character's deaths
    pub my_deaths: u32,
    /// Seconds in boss combat / from first pull start to last pull end
    pub pull_secs: i64,
    pub span_secs: i64,
    /// First instance entry to the final kill (cleared) or the last exit;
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

/// Points one pull of the open log at the run it belongs to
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
    /// Every tag used on any run, for the tag picker
    pub tags: Vec<String>,
}

/// One boss of a run, in definition order (unknown bosses after).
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
    /// Not pulled in this run
    pub skipped: bool,
}

/// One player across the run's boss pulls and trash fights.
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
    /// Seconds of the boss pulls and trash fights they were in
    pub combat_secs: i64,
    /// Deaths per boss, aligned with `RunDetail::bosses`
    pub deaths_by_boss: Vec<u32>,
}

/// One trash fight of a run, for the timeline
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrashFight {
    pub start_ms: i64,
    pub secs: i64,
    pub deaths: u32,
}

/// One discipline a player appeared as, with icon names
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
    /// The run's pulls, chronological
    pub pulls: Vec<PullRow>,
    /// Who died first in each pull, aligned with `pulls`
    #[serde(default)]
    pub first_deaths: Vec<Option<String>>,
    /// Their item rating on that pull, aligned with `first_deaths` (8.0+)
    #[serde(default)]
    pub first_death_ratings: Vec<Option<u16>>,
    /// Trash fights in the run's window, chronological
    #[serde(default)]
    pub trash: Vec<TrashFight>,
    /// Start of the run's window (first instance entry, or the previous
    /// run's final kill); its length is `run.instance_secs`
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
