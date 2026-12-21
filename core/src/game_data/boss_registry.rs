//! `is_boss` of every entity in the installed area's definitions: the boss
//! damage source of truth for the NPCs the definitions know.

use hashbrown::HashMap;
use std::sync::{LazyLock, RwLock};

/// `is_boss` of every entity in the installed definitions (npc_id -> is_boss)
static DEFINED_BOSS_FLAGS: LazyLock<RwLock<HashMap<i64, bool>>> = LazyLock::new(|| RwLock::new(HashMap::new()));

/// Replace the flags with those of a new definition set; an id two entities
/// share is a boss if either one is.
pub(crate) fn set_defined_entities(entities: impl IntoIterator<Item = (i64, bool)>) {
    let mut flags = DEFINED_BOSS_FLAGS.write().unwrap_or_else(|p| p.into_inner());
    flags.clear();
    for (npc_id, is_boss) in entities {
        *flags.entry(npc_id).or_insert(false) |= is_boss;
    }
}

/// Whether any boss definitions are loaded (the hardcoded table is then ignored)
pub(crate) fn definitions_loaded() -> bool {
    DEFINED_BOSS_FLAGS.read().is_ok_and(|flags| !flags.is_empty())
}

/// The loaded definitions' `is_boss` for an NPC; None when no definition knows it
pub(crate) fn defined_is_boss(npc_id: i64) -> Option<bool> {
    DEFINED_BOSS_FLAGS.read().ok()?.get(&npc_id).copied()
}
