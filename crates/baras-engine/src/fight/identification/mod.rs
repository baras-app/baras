mod detect;
mod line_trigger;
mod pull;

use std::sync::Arc;

use baras_types::InstanceKind;
use hashbrown::HashSet;

use crate::dsl::{AreaBosses, LoadedBoss};
use crate::game_data::{Difficulty, PvpAreaKind, Unknown, difficulty_allows, instance_context, pvp_area_kind};
use crate::session::AreaInfo;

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
    pub(in crate::fight) boss_definitions: Arc<AreaBosses>,
    pub(in crate::fight) active_boss_idx: Option<usize>,
    /// Boss def indices whose encounter_trigger fired, deferred to the fallback timeout.
    pub boss_encounter_triggers_pending: HashSet<usize>,
    /// A `single_instance` boss has targeted a player in this encounter (the pull marker)
    pub boss_engaged: bool,
}

impl Identification {
    // ─── Area and difficulty ────────────────────────────────────────────────

    pub(crate) fn set_area(&mut self, area: &AreaInfo) {
        let known = |id: i64| Some(id).filter(|id| *id != 0);
        let named = |name: &str| Some(name.to_string()).filter(|name| !name.is_empty());
        self.area_id = known(area.area_id);
        self.area_name = named(&area.area_name);
        self.area_entered_line = area.entered_at_line;
        self.difficulty = Difficulty::from_difficulty_id(area.difficulty_id);
        self.difficulty_id = known(area.difficulty_id);
        self.difficulty_name = named(&area.difficulty_name);
    }

    pub fn pvp_kind(&self) -> Option<PvpAreaKind> {
        self.area_id.and_then(pvp_area_kind)
    }

    pub fn content(&self) -> InstanceKind {
        instance_context(self.area_id.unwrap_or(0), self.difficulty_id.unwrap_or(0)).0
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
