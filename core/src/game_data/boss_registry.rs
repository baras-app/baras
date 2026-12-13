//! Dynamic HP overlay entity registry
//!
//! Tracks NPC IDs and display names for entities that should appear on the
//! Boss HP overlay. This allows custom entities from TOML configs to show
//! on the HP bar without requiring code changes.
//!
//! The registry is populated from `show_on_hp_overlay` entity definitions.
//! Next to it, every entity of the loaded definitions records its `is_boss`
//! flag: the boss damage source of truth for the NPCs the definitions know.

use hashbrown::HashMap;
use std::sync::{LazyLock, RwLock};

/// Global registry of HP overlay entities (npc_id -> display_name)
static HP_OVERLAY_REGISTRY: LazyLock<RwLock<HashMap<i64, String>>> = LazyLock::new(|| RwLock::new(HashMap::new()));

/// `is_boss` of every entity in the loaded definitions (npc_id -> is_boss)
static DEFINED_BOSS_FLAGS: LazyLock<RwLock<HashMap<i64, bool>>> = LazyLock::new(|| RwLock::new(HashMap::new()));

/// Register an entity for HP overlay display.
/// Called when boss definitions are loaded (e.g., on AreaEntered).
pub fn register_hp_overlay_entity(npc_id: i64, name: &str) {
    if let Ok(mut registry) = HP_OVERLAY_REGISTRY.write() {
        registry.insert(npc_id, name.to_string());
    }
}

/// Record a defined entity's `is_boss`; an id two entities share is a boss
/// if either one is.
pub fn register_defined_entity(npc_id: i64, is_boss: bool) {
    if let Ok(mut flags) = DEFINED_BOSS_FLAGS.write() {
        *flags.entry(npc_id).or_insert(false) |= is_boss;
    }
}

/// Whether any boss definitions are loaded (the hardcoded table is then ignored)
pub fn definitions_loaded() -> bool {
    DEFINED_BOSS_FLAGS.read().is_ok_and(|flags| !flags.is_empty())
}

/// The loaded definitions' `is_boss` for an NPC; None when no definition knows it
pub fn defined_is_boss(npc_id: i64) -> Option<bool> {
    DEFINED_BOSS_FLAGS.read().ok()?.get(&npc_id).copied()
}

/// Clear all registered HP overlay entities and defined boss flags.
/// Called when leaving an area or resetting definitions.
pub fn clear_boss_registry() {
    if let Ok(mut registry) = HP_OVERLAY_REGISTRY.write() {
        registry.clear();
    }
    if let Ok(mut flags) = DEFINED_BOSS_FLAGS.write() {
        flags.clear();
    }
}

/// Look up the display name for a registered HP overlay entity.
/// Returns None if not registered or lock failed.
pub fn lookup_registered_name(npc_id: i64) -> Option<String> {
    HP_OVERLAY_REGISTRY.read().ok().and_then(|r| r.get(&npc_id).cloned())
}

