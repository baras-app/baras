use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use baras_types::InstanceKind;
use chrono::NaiveDateTime;
use hashbrown::HashSet;

use super::area_rules::AreaRules;
use super::saved::{SavedSession, SessionState};
use crate::dsl::{AreaBosses, AreaDefinitions, LoadedBoss, OperationTimerStart, TrashCombatEnd};
use crate::encounter::summary::{EncounterHistory, FinishedFight, finished_fight};
use crate::encounter::{CombatEncounter, EncounterState, PhaseType};
use crate::game_data::{Difficulty, instance_context};
use crate::game_time::GameTime;

/// Reads and writes like the `SavedSession` in it. A new field goes in there, or here if no checkpoint needs it
#[derive(Debug, Clone)]
pub struct SessionCache {
    saved: SavedSession,
    current: CombatEncounter,
    previous: Option<CombatEncounter>,
    pub encounter_history: EncounterHistory,
    rules: AreaRules,
}

impl Deref for SessionCache {
    type Target = SavedSession;

    fn deref(&self) -> &SavedSession {
        &self.saved
    }
}

impl DerefMut for SessionCache {
    fn deref_mut(&mut self) -> &mut SavedSession {
        &mut self.saved
    }
}

impl Default for SessionCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionCache {
    pub fn new() -> Self {
        Self::waiting(SavedSession::default(), EncounterHistory::new(), 0, HashSet::new())
    }

    /// For encounter `id`, still without definitions
    fn waiting(saved: SavedSession, encounter_history: EncounterHistory, id: u64, dead_npc_ids: HashSet<i64>) -> Self {
        let mut session = Self {
            saved,
            current: CombatEncounter::new(id),
            previous: None,
            encounter_history,
            rules: AreaRules::default(),
        };
        session.current = session.new_encounter(id, dead_npc_ids);
        session
    }

    /// Right after a pull ended: nothing of the current encounter is kept but its id and the dead before it
    pub(crate) fn state(&self) -> SessionState {
        // Every field by name, so a new one does not compile until it is saved or left out on purpose
        let Self {
            saved,
            current,
            previous: _,
            encounter_history,
            // Comes with the area's definitions
            rules: _,
        } = self;
        let mut dead_npcs: Vec<i64> = current.roster.prior_dead_npcs().iter().copied().collect();
        dead_npcs.sort_unstable();
        SessionState {
            saved: saved.clone(),
            encounter_id: current.id,
            dead_npcs,
            pull_counts: encounter_history.pull_counts().clone(),
        }
    }

    /// Still without definitions
    pub(crate) fn from_state(state: SessionState, fights: Vec<FinishedFight>) -> Self {
        let SessionState {
            saved,
            encounter_id,
            dead_npcs,
            pull_counts,
        } = state;
        let history = EncounterHistory::restored(fights, pull_counts);
        Self::waiting(saved, history, encounter_id, HashSet::from_iter(dead_npcs))
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Encounters
    // ═══════════════════════════════════════════════════════════════════════

    fn finalize_current_encounter(&mut self) {
        let encounter = &self.current;
        if encounter.lifecycle.state == EncounterState::NotStarted {
            return;
        }
        let saved = &mut self.saved;
        let (new_instance, instance_entered) = saved.instances.end_fight(encounter);
        if let Some(fight) = finished_fight(
            encounter,
            &saved.current_area,
            &mut self.encounter_history,
            &saved.player_disciplines,
            saved.player.id,
            new_instance,
            instance_entered.map(GameTime::from_log),
        ) {
            if fight.success && fight.boss_name.is_some() {
                saved.instances.record_boss_kill(fight.kind);
            }
            self.encounter_history.add(fight);
        }
    }

    pub fn push_new_encounter(&mut self) -> u64 {
        // A PvP round keeps the match's running medal count (a round without
        // awards still shows the count carried from earlier rounds)
        let medals = self.saved.pvp_medals;
        let enc = &mut self.current;
        if enc.is_pvp() && enc.lifecycle.state != EncounterState::NotStarted {
            enc.pvp.score.medals = enc.pvp.score.medals.max(medals);
        }

        self.finalize_current_encounter();

        let npcs = self.current.roster.npcs.values();
        let dead_npc_ids = npcs.filter(|npc| npc.is_dead).map(|npc| npc.log_id).collect();

        let id = self.current.id + 1;
        let encounter = self.new_encounter(id, dead_npc_ids);
        self.previous = Some(std::mem::replace(&mut self.current, encounter));
        id
    }

    fn new_encounter(&self, id: u64, dead_npc_ids: HashSet<i64>) -> CombatEncounter {
        let mut encounter = match self.local_player() {
            Some(player) => CombatEncounter::with_player(id, player.clone()),
            None => CombatEncounter::new(id),
        };

        if !dead_npc_ids.is_empty() {
            tracing::debug!(
                "[ENCOUNTER] Carrying {} dead NPC log_ids from prior encounter into new encounter ID={}",
                dead_npc_ids.len(),
                id
            );
            encounter.roster.set_prior_dead_npcs(dead_npc_ids);
        }

        let area = &self.current_area;
        let known = |id: i64| Some(id).filter(|id| *id != 0);
        let named = |name: &str| Some(name.to_string()).filter(|name| !name.is_empty());
        encounter.ident.set_difficulty_info(
            Difficulty::from_difficulty_id(area.difficulty_id),
            known(area.difficulty_id),
            named(&area.difficulty_name),
        );
        encounter
            .ident
            .set_area(known(area.area_id), named(&area.area_name), area.entered_at_line);
        encounter.ident.load_boss_definitions(Arc::clone(&self.rules.bosses));

        tracing::info!(
            "[ENCOUNTER] Creating new encounter ID={}, boss_defs={}",
            id,
            self.rules.bosses.len()
        );
        encounter
    }

    pub fn current_encounter(&self) -> &CombatEncounter {
        &self.current
    }

    pub fn current_encounter_mut(&mut self) -> &mut CombatEncounter {
        &mut self.current
    }

    pub fn encounters(&self) -> impl DoubleEndedIterator<Item = &CombatEncounter> {
        self.previous.iter().chain(std::iter::once(&self.current))
    }

    pub fn last_combat_encounter(&self) -> Option<&CombatEncounter> {
        self.encounters()
            .rfind(|e| e.lifecycle.state != EncounterState::NotStarted)
    }

    pub(crate) fn is_in_grace_window(&self) -> bool {
        matches!(self.current.lifecycle.state, EncounterState::PostCombat { .. })
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Definitions
    // ═══════════════════════════════════════════════════════════════════════

    pub fn boss_definitions(&self) -> &[LoadedBoss] {
        &self.rules.bosses
    }

    /// `force` is a user edit reload: replaces the running encounter's definitions and keeps a start that
    /// already fired in the same area.
    pub fn install_area_definitions(&mut self, area_id: i64, defs: AreaDefinitions, force: bool) {
        let fired = &mut self.saved.instances.timer_start_fired;
        *fired = force && *fired && self.rules.timer_start(area_id).is_some();
        self.load_boss_definitions(defs.bosses, force);
        self.rules.area_id = area_id;
        self.rules.timer_start = defs.timer_start;
        self.rules.combat_end = defs.combat_end;
    }

    /// Without `force`, the current encounter is only updated before combat or when it has none, so a
    /// mid-fight death and revive in another area doesn't clobber the fight; `force` is hot-reload.
    pub fn load_boss_definitions(&mut self, definitions: Vec<LoadedBoss>, force: bool) {
        let definitions = Arc::new(AreaBosses::from(definitions));
        self.rules.bosses = Arc::clone(&definitions);

        let enc = &mut self.current;
        if force || enc.boss_definitions().is_empty() || enc.lifecycle.state == EncounterState::NotStarted {
            enc.ident.load_boss_definitions(definitions);
        }
    }

    pub fn combat_end(&self) -> Option<&TrashCombatEnd> {
        self.rules.combat_end(self.current_area.area_id)
    }

    pub fn pending_timer_start(&self) -> Option<&OperationTimerStart> {
        if self.instances.timer_start_fired {
            return None;
        }
        self.rules.timer_start(self.current_area.area_id)
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Instances
    // ═══════════════════════════════════════════════════════════════════════

    pub(crate) fn enter_area(&mut self, at: NaiveDateTime, instanced: bool) {
        let saved = &mut self.saved;
        saved.instances.enter_area(&saved.current_area, at, instanced);
    }

    pub(crate) fn observe_npc(&mut self, log_id: i64) {
        let saved = &mut self.saved;
        saved.instances.observe_npc(&saved.current_area, log_id);
    }

    pub(crate) fn mark_timer_start_fired(&mut self, at: NaiveDateTime) {
        self.instances.timer_start_fired = true;
        self.record_timer_start(at);
    }

    pub(crate) fn record_timer_start(&mut self, at: NaiveDateTime) {
        let saved = &mut self.saved;
        saved.instances.record_timer_start(&saved.current_area, at);
    }

    /// A flashpoint or warzone runs from its entry, an operation from its start-region crossing,
    /// else its first boss pull.
    pub fn recorded_run_start(&self) -> Option<NaiveDateTime> {
        let area = &self.current_area;
        match instance_context(area.area_id, area.difficulty_id).0 {
            InstanceKind::Flashpoint | InstanceKind::Pvp => area.entered_at,
            InstanceKind::Operation => {
                let fights = self.encounter_history.summaries().iter();
                let pulls = fights
                    .filter(|f| f.kind == PhaseType::Raid && f.area_id == area.area_id)
                    .map(|f| f.started_at.whole_second().naive());
                self.instances.run_start(area, pulls)
            }
            InstanceKind::OpenWorld => None,
        }
    }
}
