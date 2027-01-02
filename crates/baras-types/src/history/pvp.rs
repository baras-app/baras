//! Arena matches are best of three rounds, each its own combat; the frontend derives every aggregate from these rows

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PvpPlayer {
    pub name: String,
    pub discipline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_rating: Option<u16>,
    pub friendly: bool,
    #[serde(default)]
    pub kills: u32,
    #[serde(default)]
    pub deaths: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PvpRound {
    pub encounter_id: u64,
    pub start_ms: i64,
    /// Decided by which team was wiped; `None` for a timeout and for warzones
    pub won: Option<bool>,
    pub duration_seconds: i64,
}

/// Arena rounds summed. Healing excludes absorbs, which count as protection
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct PvpStats {
    pub damage: i64,
    pub healing: i64,
    pub protection: i64,
    pub taken: i64,
    pub killing_blows: u32,
    pub participation_kills: u32,
    pub deaths: u32,
    pub medals: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PvpMatchRow {
    pub filename: String,
    /// Only when the file still exists on disk
    pub path: Option<String>,
    /// Row key within the log
    pub start_ms: i64,
    /// For "open in Data Explorer"
    pub encounter_id: u64,
    pub character: String,
    pub timestamp: String,
    /// Empty when unknown
    pub server: String,
    pub game_version: String,
    pub area_id: i64,
    pub map: String,
    pub arena: bool,
    /// `None` when rounds didn't decide it (timeouts, a quit) and for every warzone (no objective score in the log)
    pub won: Option<bool>,
    pub rounds: Vec<PvpRound>,
    pub duration_seconds: i64,
    pub discipline: Option<String>,
    /// "Tank" | "Healer" | "Dps"
    pub role: Option<String>,
    pub role_icon: Option<String>,
    pub discipline_icon: Option<String>,
    pub players: Vec<PvpPlayer>,
    /// None in history from before they were recorded
    #[serde(default)]
    pub stats: Option<PvpStats>,
    /// Keyed as a pull by the first round's `start_ms`; filled in from library meta when served
    #[serde(default)]
    pub hidden: bool,
}

impl PvpMatchRow {
    pub fn score(&self) -> (u8, u8) {
        self.rounds.iter().fold((0, 0), |(w, l), r| match r.won {
            Some(true) => (w + 1, l),
            Some(false) => (w, l + 1),
            None => (w, l),
        })
    }
}
