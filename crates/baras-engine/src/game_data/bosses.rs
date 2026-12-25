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

/// Information about a boss entity
#[derive(Debug, Clone)]
pub struct BossInfo {
    pub content_type: ContentType,
    pub boss: &'static str,
}

/// Boss info for an open-world boss or the training dummy
pub fn lookup_boss(entity_id: i64) -> Option<&'static BossInfo> {
    BOSS_LOOKUP.get(&entity_id)
}
