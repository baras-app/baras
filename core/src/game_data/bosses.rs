//! Boss identification for content without encounter definitions
//!
//! The encounter definitions (TOML DSL, `is_boss` entities and their ids) are
//! the source of truth for every operation, flashpoint, uprising and lair. This
//! table only covers what has no definitions: open-world bosses and the
//! training dummy. Data sourced from Orbs SWTOR Combat Parser.

use hashbrown::HashMap;
use std::sync::LazyLock;

use super::world_bosses::WORLD_BOSS_DATA;

static BOSS_LOOKUP: LazyLock<HashMap<i64, BossInfo>> =
    LazyLock::new(|| WORLD_BOSS_DATA.iter().map(|(id, info)| (*id, info.clone())).collect());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContentType {
    TrainingDummy,
    OpenWorld,
}

/// Game difficulty IDs (language-independent)
#[allow(unused)]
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

/// Difficulty mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Difficulty {
    // 4-man (Flashpoints, Uprisings)
    Story4,
    Veteran4,
    Master4,
    // 8-man
    Story8,
    Veteran8,
    Master8,
    // 16-man
    Story16,
    Veteran16,
    Master16,
}

impl Difficulty {
    /// Returns the group size (4, 8, or 16)
    pub fn group_size(&self) -> u8 {
        match self {
            Difficulty::Story4 | Difficulty::Veteran4 | Difficulty::Master4 => 4,
            Difficulty::Story8 | Difficulty::Veteran8 | Difficulty::Master8 => 8,
            Difficulty::Story16 | Difficulty::Veteran16 | Difficulty::Master16 => 16,
        }
    }

    /// Parse from game difficulty ID (language-independent, preferred method)
    pub fn from_difficulty_id(id: i64) -> Option<Self> {
        match id {
            difficulty_id::STORY_8 => Some(Difficulty::Story8),
            difficulty_id::VETERAN_8 => Some(Difficulty::Veteran8),
            difficulty_id::STORY_16 => Some(Difficulty::Story16),
            difficulty_id::VETERAN_16 => Some(Difficulty::Veteran16),
            difficulty_id::MASTER_8 => Some(Difficulty::Master8),
            difficulty_id::MASTER_16 => Some(Difficulty::Master16),
            difficulty_id::STORY_4 => Some(Difficulty::Story4),
            difficulty_id::VETERAN_4 => Some(Difficulty::Veteran4),
            difficulty_id::MASTER_4 => Some(Difficulty::Master4),
            _ => None,
        }
    }

    /// Short display label: tier + group size (e.g., "Master 8")
    pub fn short_label(&self) -> &'static str {
        match self {
            Difficulty::Story4 => "Story 4",
            Difficulty::Veteran4 => "Veteran 4",
            Difficulty::Master4 => "Master 4",
            Difficulty::Story8 => "Story 8",
            Difficulty::Veteran8 => "Veteran 8",
            Difficulty::Master8 => "Master 8",
            Difficulty::Story16 => "Story 16",
            Difficulty::Veteran16 => "Veteran 16",
            Difficulty::Master16 => "Master 16",
        }
    }

    /// Percentile table path on Parsely for a boss slug: `{slug}/{mode}/{size}`
    pub fn parsely_rating_path(&self, slug: &str) -> String {
        let mode = match self.config_key() {
            "story" => "sm",
            "veteran" => "hm",
            _ => "mm",
        };
        format!("{slug}/{mode}/{}", self.group_size())
    }

    /// Config key for TOML serialization (e.g., "veteran", "master", "story")
    pub fn config_key(&self) -> &'static str {
        match self {
            Difficulty::Story4 | Difficulty::Story8 | Difficulty::Story16 => "story",
            Difficulty::Veteran4 | Difficulty::Veteran8 | Difficulty::Veteran16 => "veteran",
            Difficulty::Master4 | Difficulty::Master8 | Difficulty::Master16 => "master",
        }
    }

    /// Check if this difficulty matches a config key (case-insensitive)
    ///
    /// Supports both tier-only keys and group-size-qualified keys:
    /// - `"veteran"` → matches Veteran4, Veteran8, Veteran16
    /// - `"veteran_8"` → matches only Veteran8
    /// - `"veteran_16"` → matches only Veteran16
    /// - `"story_16"` → matches only Story16
    pub fn matches_config_key(&self, key: &str) -> bool {
        let key_lower = key.to_ascii_lowercase();

        // Try compound key first (e.g., "veteran_16", "story_8")
        if let Some((tier, size_str)) = key_lower.rsplit_once('_')
            && let Ok(size) = size_str.parse::<u8>()
            && (size == 4 || size == 8 || size == 16)
        {
            return self.config_key() == tier && self.group_size() == size;
        }

        // Fall back to tier-only match (e.g., "veteran" matches both 8 and 16)
        self.config_key() == key_lower
    }

    /// Whether this is the highest tier among a boss's `difficulties`
    /// (empty = every tier, so master)
    pub fn is_top_tier_of(&self, tiers: &[String]) -> bool {
        const ORDER: [&str; 3] = ["story", "veteran", "master"];
        let rank = |t: &str| ORDER.iter().position(|o| t.eq_ignore_ascii_case(o));
        let top = tiers
            .iter()
            .filter_map(|t| rank(t.split('_').next().unwrap_or(t)))
            .max();
        rank(self.config_key()) == Some(top.unwrap_or(ORDER.len() - 1))
    }
}

/// Information about a boss entity
#[derive(Debug, Clone)]
pub struct BossInfo {
    pub content_type: ContentType,
    pub operation: &'static str,
    pub boss: &'static str,
    pub difficulty: Option<Difficulty>,
    /// True if this entity's death marks the encounter as complete
    pub is_kill_target: bool,
}

/// Boss info for an open-world boss or the training dummy
pub fn lookup_boss(entity_id: i64) -> Option<&'static BossInfo> {
    BOSS_LOOKUP.get(&entity_id)
}

/// Whether damage to an NPC counts as boss damage. With definitions loaded
/// only their `is_boss` counts (an NPC they don't list is no boss); the
/// hardcoded table is the fallback for areas without definitions only.
pub fn is_boss(entity_id: i64) -> bool {
    boss_by_precedence(
        super::boss_registry::defined_is_boss(entity_id),
        super::boss_registry::definitions_loaded(),
        BOSS_LOOKUP.contains_key(&entity_id),
    )
}

fn boss_by_precedence(defined: Option<bool>, definitions_loaded: bool, hardcoded: bool) -> bool {
    if definitions_loaded {
        defined.unwrap_or(false)
    } else {
        hardcoded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_defined_entity_decides_boss_damage_over_the_hardcoded_table() {
        // Definitions loaded: their flag decides, and an NPC they don't list
        // is no boss, whatever the old table says
        assert!(!boss_by_precedence(Some(false), true, true));
        assert!(boss_by_precedence(Some(true), true, false));
        assert!(!boss_by_precedence(None, true, true));
        // No definitions loaded: the old table is the fallback
        assert!(boss_by_precedence(None, false, true));
        assert!(!boss_by_precedence(None, false, false));
    }

    #[test]
    fn test_matches_config_key_tier_only() {
        // Plain tier keys match all group sizes
        assert!(Difficulty::Story8.matches_config_key("story"));
        assert!(Difficulty::Story16.matches_config_key("story"));
        assert!(Difficulty::Veteran8.matches_config_key("veteran"));
        assert!(Difficulty::Veteran16.matches_config_key("veteran"));
        assert!(Difficulty::Veteran4.matches_config_key("veteran"));
        assert!(Difficulty::Master8.matches_config_key("master"));
        assert!(Difficulty::Master16.matches_config_key("master"));
        assert!(Difficulty::Master4.matches_config_key("master"));

        // Non-matching tiers
        assert!(!Difficulty::Story8.matches_config_key("veteran"));
        assert!(!Difficulty::Veteran8.matches_config_key("master"));
        assert!(!Difficulty::Master8.matches_config_key("story"));
    }

    #[test]
    fn test_matches_config_key_compound_8() {
        // 8-man compound keys
        assert!(Difficulty::Story8.matches_config_key("story_8"));
        assert!(!Difficulty::Story16.matches_config_key("story_8"));

        assert!(Difficulty::Veteran8.matches_config_key("veteran_8"));
        assert!(!Difficulty::Veteran16.matches_config_key("veteran_8"));
        assert!(!Difficulty::Veteran4.matches_config_key("veteran_8"));

        assert!(Difficulty::Master8.matches_config_key("master_8"));
        assert!(!Difficulty::Master16.matches_config_key("master_8"));
        assert!(!Difficulty::Master4.matches_config_key("master_8"));
    }

    #[test]
    fn test_matches_config_key_compound_16() {
        // 16-man compound keys
        assert!(Difficulty::Story16.matches_config_key("story_16"));
        assert!(!Difficulty::Story8.matches_config_key("story_16"));

        assert!(Difficulty::Veteran16.matches_config_key("veteran_16"));
        assert!(!Difficulty::Veteran8.matches_config_key("veteran_16"));
        assert!(!Difficulty::Veteran4.matches_config_key("veteran_16"));

        assert!(Difficulty::Master16.matches_config_key("master_16"));
        assert!(!Difficulty::Master8.matches_config_key("master_16"));
        assert!(!Difficulty::Master4.matches_config_key("master_16"));
    }

    #[test]
    fn test_matches_config_key_compound_4() {
        // 4-man compound keys
        assert!(Difficulty::Veteran4.matches_config_key("veteran_4"));
        assert!(!Difficulty::Veteran8.matches_config_key("veteran_4"));
        assert!(!Difficulty::Veteran16.matches_config_key("veteran_4"));

        assert!(Difficulty::Master4.matches_config_key("master_4"));
        assert!(!Difficulty::Master8.matches_config_key("master_4"));
        assert!(!Difficulty::Master16.matches_config_key("master_4"));
    }

    #[test]
    fn test_matches_config_key_case_insensitive() {
        assert!(Difficulty::Veteran8.matches_config_key("Veteran"));
        assert!(Difficulty::Veteran8.matches_config_key("VETERAN"));
        assert!(Difficulty::Veteran16.matches_config_key("Veteran_16"));
        assert!(Difficulty::Veteran16.matches_config_key("VETERAN_16"));
    }

    #[test]
    fn test_matches_config_key_invalid_compound() {
        // Invalid suffixes should not match as compound keys
        // "story_99" has suffix 99, which is not 4/8/16, so falls back to plain match
        assert!(!Difficulty::Story8.matches_config_key("story_99"));
        // "veteran_" is not a valid compound key
        assert!(!Difficulty::Veteran8.matches_config_key("veteran_"));
    }
}
