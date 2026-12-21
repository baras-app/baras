//! Which fight this is: area and difficulty, the area's boss definitions,
//! the active boss, and the pull/reset detection around it

mod detect;
mod pull;

use std::sync::Arc;

use hashbrown::HashSet;

use crate::dsl::LoadedBoss;
use crate::game_data::{Difficulty, PvpAreaKind, pvp_area_kind};

pub(crate) use detect::detect_boss;
pub(crate) use pull::{demote_to_trash, detect_boss_pull, detect_boss_reset, detect_pull_during_trash};

#[derive(Debug, Clone, Default)]
pub struct Identification {
    /// Encounter difficulty (set from current area)
    pub difficulty: Option<Difficulty>,
    /// Area ID from game (primary matching key for timers)
    pub area_id: Option<i64>,
    /// Area name from game (for display/logging)
    pub area_name: Option<String>,
    /// Difficulty ID from game (for encounter classification)
    pub difficulty_id: Option<i64>,
    /// Difficulty name from game (for display)
    pub difficulty_name: Option<String>,
    /// Line number of the AreaEntered event for this encounter's area.
    /// Used for per-encounter Parsely uploads to include server info.
    pub area_entered_line: Option<u64>,
    /// Boss definitions for current area (Arc for zero-copy sharing)
    pub(in crate::encounter) boss_definitions: Arc<Vec<LoadedBoss>>,
    /// Index into boss_definitions for active boss (if detected)
    pub(in crate::encounter) active_boss_idx: Option<usize>,
    /// Boss def indices whose encounter_trigger fired but are deferred to fallback timeout.
    /// Used by definitions with both encounter_trigger and encounter_trigger_fallback_secs.
    pub boss_encounter_triggers_pending: HashSet<usize>,
    /// A `single_instance` boss has targeted a player in this encounter (the pull marker)
    pub boss_engaged: bool,
}

impl Identification {
    // ─── Area and difficulty ────────────────────────────────────────────────

    /// Set the encounter difficulty
    pub fn set_difficulty(&mut self, difficulty: Option<Difficulty>) {
        self.difficulty = difficulty;
    }

    /// Set the encounter difficulty with full info (ID, name, parsed enum)
    pub(crate) fn set_difficulty_info(
        &mut self,
        difficulty: Option<Difficulty>,
        difficulty_id: Option<i64>,
        difficulty_name: Option<String>,
    ) {
        self.difficulty = difficulty;
        self.difficulty_id = difficulty_id;
        self.difficulty_name = difficulty_name;
    }

    /// Set the area context for this encounter (including AreaEntered line number)
    pub fn set_area(&mut self, area_id: Option<i64>, area_name: Option<String>, area_entered_line: Option<u64>) {
        self.area_id = area_id;
        self.area_name = area_name;
        self.area_entered_line = area_entered_line;
    }

    /// PvP instance kind for this encounter's area, if any.
    pub fn pvp_kind(&self) -> Option<PvpAreaKind> {
        self.area_id.and_then(pvp_area_kind)
    }

    /// Whether this encounter takes place in an 8-player PvP warzone.
    /// Warzone matches are one contiguous encounter: respawns, revives, and
    /// ExitCombat events never split; only zoning out ends the match.
    pub fn is_warzone(&self) -> bool {
        self.pvp_kind() == Some(PvpAreaKind::Warzone)
    }

    /// Whether this encounter takes place in any PvP instance (warzone or arena).
    pub fn is_pvp(&self) -> bool {
        self.pvp_kind().is_some()
    }

    // ─── Boss definitions ───────────────────────────────────────────────────

    /// Load boss definitions for the current area (takes Arc for zero-copy sharing)
    pub fn load_boss_definitions(&mut self, definitions: Arc<Vec<LoadedBoss>>) {
        self.boss_definitions = definitions;
        self.active_boss_idx = None;
    }

    /// Get the currently loaded boss definitions
    pub fn boss_definitions(&self) -> &[LoadedBoss] {
        &self.boss_definitions
    }

    /// Get the Arc to boss definitions (for cheap cloning in hot paths)
    pub fn boss_definitions_arc(&self) -> Arc<Vec<LoadedBoss>> {
        Arc::clone(&self.boss_definitions)
    }

    /// Get the active boss definition (if a boss is detected)
    pub fn active_boss_definition(&self) -> Option<&LoadedBoss> {
        self.active_boss_idx.map(|idx| &self.boss_definitions[idx])
    }

    /// Set the active boss by definition index
    pub(crate) fn set_active_boss_idx(&mut self, idx: Option<usize>) {
        self.active_boss_idx = idx;
    }

    /// Get the active boss definition index
    pub fn active_boss_idx(&self) -> Option<usize> {
        self.active_boss_idx
    }

    /// Whether the active boss holds the pull open until its victory trigger
    /// fires (`hold_combat_until_victory`) on the current difficulty. False when
    /// `victory_trigger_difficulties` is set and doesn't match (e.g. Trandoshan
    /// Squad only on Master).
    pub(crate) fn holds_until_victory(&self) -> bool {
        let Some(boss) = self.active_boss_definition() else {
            return false;
        };
        if !boss.hold_combat_until_victory {
            return false;
        }
        if boss.victory_trigger_difficulties.is_empty() {
            return true;
        }
        self.difficulty
            .as_ref()
            .map(|d| {
                boss.victory_trigger_difficulties
                    .iter()
                    .any(|vd| d.matches_config_key(vd))
            })
            .unwrap_or(true) // default to true if difficulty unknown
    }

    /// The active boss opts into `wipe_revokes_victory` (see the definition field).
    pub(crate) fn wipe_revokes_victory(&self) -> bool {
        self.active_boss_idx()
            .is_some_and(|idx| self.boss_definitions()[idx].wipe_revokes_victory)
    }
}
