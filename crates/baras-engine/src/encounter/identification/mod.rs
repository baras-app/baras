mod detect;
mod line_trigger;
mod pull;

use std::sync::Arc;

use hashbrown::HashSet;

use crate::dsl::{AreaBosses, LoadedBoss};
use crate::game_data::{Difficulty, PvpAreaKind, Unknown, difficulty_allows, pvp_area_kind};

pub(crate) use detect::detect_boss;
pub(crate) use pull::{demote_to_trash, detect_boss_pull, detect_boss_reset, detect_pull_during_trash};

#[derive(Debug, Clone, Default)]
pub struct Identification {
    pub difficulty: Option<Difficulty>,
    /// Primary matching key for timers
    pub area_id: Option<i64>,
    pub area_name: Option<String>,
    pub difficulty_id: Option<i64>,
    pub difficulty_name: Option<String>,
    /// Used for per-encounter Parsely uploads to include server info.
    pub area_entered_line: Option<u64>,
    pub(in crate::encounter) boss_definitions: Arc<AreaBosses>,
    pub(in crate::encounter) active_boss_idx: Option<usize>,
    /// Boss def indices whose encounter_trigger fired, deferred to the fallback timeout.
    pub boss_encounter_triggers_pending: HashSet<usize>,
    /// A `single_instance` boss has targeted a player in this encounter (the pull marker)
    pub boss_engaged: bool,
}

impl Identification {
    // ─── Area and difficulty ────────────────────────────────────────────────

    pub fn set_difficulty(&mut self, difficulty: Option<Difficulty>) {
        self.difficulty = difficulty;
    }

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

    pub fn set_area(&mut self, area_id: Option<i64>, area_name: Option<String>, area_entered_line: Option<u64>) {
        self.area_id = area_id;
        self.area_name = area_name;
        self.area_entered_line = area_entered_line;
    }

    pub fn pvp_kind(&self) -> Option<PvpAreaKind> {
        self.area_id.and_then(pvp_area_kind)
    }

    /// Warzone matches are one contiguous encounter: respawns, revives and ExitCombat never split; only zoning out
    /// ends the match.
    pub fn is_warzone(&self) -> bool {
        self.pvp_kind() == Some(PvpAreaKind::Warzone)
    }

    pub fn is_pvp(&self) -> bool {
        self.pvp_kind().is_some()
    }

    // ─── Boss definitions ───────────────────────────────────────────────────

    pub fn load_boss_definitions(&mut self, definitions: Arc<AreaBosses>) {
        self.boss_definitions = definitions;
        self.active_boss_idx = None;
    }

    pub fn boss_definitions(&self) -> &[LoadedBoss] {
        &self.boss_definitions
    }

    pub fn boss_definitions_arc(&self) -> Arc<AreaBosses> {
        Arc::clone(&self.boss_definitions)
    }

    pub(crate) fn is_boss_npc(&self, npc_id: i64) -> bool {
        self.boss_definitions.is_boss_npc(npc_id)
    }

    pub fn active_boss_definition(&self) -> Option<&LoadedBoss> {
        self.active_boss_idx.map(|idx| &self.boss_definitions[idx])
    }

    pub(crate) fn set_active_boss_idx(&mut self, idx: Option<usize>) {
        self.active_boss_idx = idx;
    }

    pub fn active_boss_idx(&self) -> Option<usize> {
        self.active_boss_idx
    }

    /// The active boss has a victory trigger for this difficulty (Trandoshan Squad's is only for Master)
    pub(crate) fn victory_trigger_applies(&self, unknown: Unknown) -> bool {
        self.active_boss_definition().is_some_and(|boss| {
            boss.victory_trigger.is_some()
                && difficulty_allows(&boss.victory_trigger_difficulties, self.difficulty, unknown)
        })
    }

    pub(crate) fn holds_until_victory(&self) -> bool {
        self.active_boss_definition().is_some_and(|boss| {
            boss.hold_combat_until_victory
                && difficulty_allows(&boss.victory_trigger_difficulties, self.difficulty, Unknown::Allowed)
        })
    }

    pub(crate) fn wipe_revokes_victory(&self) -> bool {
        self.active_boss_idx()
            .is_some_and(|idx| self.boss_definitions()[idx].wipe_revokes_victory)
    }
}
