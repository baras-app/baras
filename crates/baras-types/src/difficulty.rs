//! The game's modes. Its id says which one in every language; where only the logged name was kept, the words do

use serde::{Deserialize, Serialize};

pub mod difficulty_id {
    pub const STORY_8: i64 = 836045448953651;
    pub const VETERAN_8: i64 = 836045448953652;
    pub const STORY_16: i64 = 836045448953653;
    pub const VETERAN_16: i64 = 836045448953654;
    pub const MASTER_8: i64 = 836045448953655;
    pub const MASTER_16: i64 = 836045448953656;
    pub const STORY_4: i64 = 836045448953658;
    pub const VETERAN_4: i64 = 836045448953657;
    pub const MASTER_4: i64 = 836045448953659;
}

/// Names of `Tier::ALL`, in its order
pub const TIERS: [&str; 3] = ["Story", "Veteran", "Master"];

/// Easiest first
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tier {
    Story,
    Veteran,
    Master,
}

impl Tier {
    pub const ALL: [Self; 3] = [Self::Story, Self::Veteran, Self::Master];

    pub fn name(self) -> &'static str {
        TIERS[self as usize]
    }

    /// In definition files
    pub fn key(self) -> &'static str {
        match self {
            Self::Story => "story",
            Self::Veteran => "veteran",
            Self::Master => "master",
        }
    }

    /// What raiders call it
    pub fn short(self) -> &'static str {
        match self {
            Self::Story => "SM",
            Self::Veteran => "HM",
            Self::Master => "NiM",
        }
    }

    /// Of its name or key, in any case
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key().eq_ignore_ascii_case(name))
    }

    /// Of a definition's difficulty: "veteran" or "veteran_8"
    pub fn of_key(key: &str) -> Option<Self> {
        Self::from_name(key.split('_').next().unwrap_or(key))
    }

    /// Kills in Story lock a boss for the day only
    pub fn locks_for_a_week(self) -> bool {
        self != Self::Story
    }
}

/// Whether a definition's difficulty names this mode: "veteran" does for every group size, "veteran_8" for one
pub fn difficulty_key_matches(key: &str, tier: Tier, size: u8) -> bool {
    match key.rsplit_once('_').map(|(t, s)| (t, s.parse::<u8>())) {
        Some((t, Ok(s))) => s == size && t.eq_ignore_ascii_case(tier.key()),
        _ => key.eq_ignore_ascii_case(tier.key()),
    }
}

/// 4 players: flashpoints and uprisings. 8 and 16: operations and lairs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Difficulty {
    Story4,
    Veteran4,
    Master4,
    Story8,
    Veteran8,
    Master8,
    Story16,
    Veteran16,
    Master16,
}

impl Difficulty {
    pub const ALL: [Self; 9] = [
        Self::Story4,
        Self::Veteran4,
        Self::Master4,
        Self::Story8,
        Self::Veteran8,
        Self::Master8,
        Self::Story16,
        Self::Veteran16,
        Self::Master16,
    ];

    /// 4, 8 or 16
    pub fn group_size(&self) -> u8 {
        match self {
            Self::Story4 | Self::Veteran4 | Self::Master4 => 4,
            Self::Story8 | Self::Veteran8 | Self::Master8 => 8,
            Self::Story16 | Self::Veteran16 | Self::Master16 => 16,
        }
    }

    pub fn tier(&self) -> Tier {
        match self {
            Self::Story4 | Self::Story8 | Self::Story16 => Tier::Story,
            Self::Veteran4 | Self::Veteran8 | Self::Veteran16 => Tier::Veteran,
            Self::Master4 | Self::Master8 | Self::Master16 => Tier::Master,
        }
    }

    pub fn from_difficulty_id(id: i64) -> Option<Self> {
        match id {
            difficulty_id::STORY_8 => Some(Self::Story8),
            difficulty_id::VETERAN_8 => Some(Self::Veteran8),
            difficulty_id::STORY_16 => Some(Self::Story16),
            difficulty_id::VETERAN_16 => Some(Self::Veteran16),
            difficulty_id::MASTER_8 => Some(Self::Master8),
            difficulty_id::MASTER_16 => Some(Self::Master16),
            difficulty_id::STORY_4 => Some(Self::Story4),
            difficulty_id::VETERAN_4 => Some(Self::Veteran4),
            difficulty_id::MASTER_4 => Some(Self::Master4),
            _ => None,
        }
    }

    /// By the id, else by the logged name
    pub fn of_log(id: i64, name: &str) -> Option<Self> {
        Self::from_difficulty_id(id).or_else(|| {
            let (tier, size) = difficulty_parts(name);
            Self::ALL
                .into_iter()
                .find(|d| Some(d.tier()) == tier && d.group_size() == size)
        })
    }

    /// "Master 8"
    pub fn short_label(&self) -> String {
        format!("{} {}", self.tier().name(), self.group_size())
    }

    pub fn matches_config_key(&self, key: &str) -> bool {
        difficulty_key_matches(key, self.tier(), self.group_size())
    }

    /// Whether this is the highest tier among a boss's `difficulties`
    /// (empty = every tier, so master)
    pub fn is_top_tier_of(&self, difficulties: &[String]) -> bool {
        let top = difficulties.iter().filter_map(|d| Tier::of_key(d)).max();
        self.tier() == top.unwrap_or(Tier::Master)
    }
}

/// `(Master, 8)` of "8 Player Master". Knows the English, German and French clients' words; size 0 without a number
pub fn difficulty_parts(name: &str) -> (Option<Tier>, u8) {
    const WORDS: [(Tier, &[&str]); 3] = [
        (Tier::Master, &["master", "meister", "maître"]),
        (Tier::Veteran, &["veteran", "vétéran"]),
        (Tier::Story, &["story", "geschichte", "histoire"]),
    ];
    let size = name
        .split(|c: char| !c.is_ascii_digit())
        .find_map(|t| t.parse().ok())
        .unwrap_or(0);
    let lower = name.to_lowercase();
    let tier = WORDS
        .into_iter()
        .find(|(_, words)| words.iter().any(|w| lower.contains(w)))
        .map(|(tier, _)| tier);
    (tier, size)
}

/// "Master 8" of "8 Player Master". A name in another language stays as logged
pub fn short_difficulty(name: &str) -> String {
    match difficulty_parts(name) {
        (None, _) => name.to_string(),
        (Some(tier), 0) => tier.name().to_string(),
        (Some(tier), size) => format!("{} {size}", tier.name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_ids_say_the_same() {
        let german = Difficulty::of_log(0, "8 Spieler, Meister");
        assert_eq!(german, Difficulty::from_difficulty_id(difficulty_id::MASTER_8));
        assert_eq!(difficulty_parts("16 Player Veteran"), (Some(Tier::Veteran), 16));
        assert_eq!(difficulty_parts("-"), (None, 0));
        assert_eq!(Difficulty::of_log(0, "8 Jugadores Veterano"), None);
        assert_eq!(short_difficulty("8 Jugadores Veterano"), "8 Jugadores Veterano");
        assert_eq!(short_difficulty("4 Player Master"), "Master 4");
    }

    #[test]
    fn top_tier_is_the_highest_the_boss_offers() {
        let tiers = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let ops = tiers(&["story", "veteran", "master"]);
        assert!(Difficulty::Master8.is_top_tier_of(&ops));
        assert!(Difficulty::Master16.is_top_tier_of(&ops));
        assert!(!Difficulty::Veteran8.is_top_tier_of(&ops));
        // No master mode (Temple of Sacrifice, R-4): veteran is the top
        let no_master = tiers(&["story", "veteran"]);
        assert!(Difficulty::Veteran16.is_top_tier_of(&no_master));
        assert!(!Difficulty::Story8.is_top_tier_of(&no_master));
        // No list means every tier: master is the top
        assert!(Difficulty::Master8.is_top_tier_of(&[]));
        assert!(!Difficulty::Veteran8.is_top_tier_of(&[]));
    }

    #[test]
    fn a_key_names_a_tier_or_one_of_its_group_sizes() {
        for (key, difficulty, matches) in [
            ("veteran", Difficulty::Veteran4, true),
            ("veteran", Difficulty::Veteran16, true),
            ("VETERAN", Difficulty::Veteran8, true),
            ("veteran", Difficulty::Master8, false),
            ("veteran_8", Difficulty::Veteran8, true),
            ("Veteran_16", Difficulty::Veteran16, true),
            ("veteran_8", Difficulty::Veteran16, false),
            ("veteran_4", Difficulty::Veteran8, false),
            ("story_16", Difficulty::Master16, false),
            ("story_99", Difficulty::Story8, false),
            ("veteran_", Difficulty::Veteran8, false),
        ] {
            assert_eq!(difficulty.matches_config_key(key), matches, "{key} {difficulty:?}");
        }
    }
}
