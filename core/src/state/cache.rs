use baras_types::InstanceKind;
use baras_types::history::{AreaSeen, InstanceVisit, LogContinuity, TimerStart};
use chrono::NaiveDateTime;

use crate::combat_log::EntityType;
use crate::context::instance_context;
use crate::dsl::{AreaDefinitions, LoadedBoss, OperationTimerStart, TrashCombatEnd};
use crate::encounter::lifecycle::determine_success;
use crate::encounter::roster::PlayerInfo;
use crate::encounter::summary::{EncounterHistory, create_encounter_summary};
use crate::encounter::{CombatEncounter, EncounterState, OverlayHealthEntry, PhaseType};
use crate::game_data::{Difficulty, clear_boss_registry, register_defined_entity, register_hp_overlay_entity};
use crate::history::InstanceLineage;
use crate::state::info::AreaInfo;
use crate::state::ipc::{ParseWorkerOutput, WorkerAreaInfo, WorkerPlayerDiscipline, WorkerPlayerInfo};
use hashbrown::{HashMap, HashSet as HashbrownSet};
use std::sync::Arc;

/// Pure storage for session state.
/// Routing logic lives in EventProcessor.
#[derive(Debug, Clone)]
pub struct SessionCache {
    // Player state
    pub player: PlayerInfo,
    pub player_initialized: bool,

    // Area state
    pub current_area: AreaInfo,

    // The encounter receiving events, and the one before it
    current: CombatEncounter,
    previous: Option<CombatEncounter>,
    next_encounter_id: u64,

    // Full encounter history for current file
    pub encounter_history: EncounterHistory,

    // Boss encounter definitions (area-scoped, copied into each encounter)
    boss_definitions: Arc<Vec<LoadedBoss>>,

    /// Region-based operation timer start for `current_area` (`None` for
    /// areas without one). `area_id` guards against stale definitions
    /// when an area without definitions is entered.
    timer_start: Option<(i64, OperationTimerStart)>,
    /// `[area.combat_end]` rule, guarded by `area_id` like `timer_start`.
    combat_end: Option<(i64, TrashCombatEnd)>,
    /// Set once the start signal fires; cleared on each area entry.
    timer_start_fired: bool,
    /// Every timer start of this session, persisted with the pull history
    pub timer_starts: Vec<TimerStart>,
    /// Instanced-area stays in this log, oldest first (see `InstanceVisit`)
    pub visits: Vec<InstanceVisit>,
    /// The current area while it is not an instanced visit (see `LogContinuity::roaming`)
    pub roaming: Option<InstanceVisit>,
    /// Every distinct area + difficulty entered in this log, in order
    pub areas_seen: Vec<AreaSeen>,
    /// The log this one resumed after a crash or disconnect (see `history::AreaResume`)
    pub resumed_from: Option<String>,
    /// The instance being played. A visit that is not a return to it (a
    /// reset) starts a new encounter section and restarts the run clock.
    lineage: Option<LiveInstance>,
    /// A reset was judged and `GameSignal::InstanceReset` is still owed
    instance_reset: bool,

    // Player discipline registry (session-scoped)
    /// Maps player entity_id -> PlayerInfo with discipline data
    /// This is the source of truth for player disciplines, updated on every DisciplineChanged event
    pub player_disciplines: HashMap<i64, PlayerInfo>,
    /// Set on area change; ability-inferred disciplines are evicted at the next
    /// encounter boundary. Deferred (not done at AreaEntered directly) so the
    /// outgoing encounter's summary snapshots disciplines before they're wiped.
    pub inferred_discipline_eviction_pending: bool,

    // Log file corruption detection
    /// True if a different character's events were detected in this log file
    /// (e.g., hibernation caused a second login to append to the same file)
    pub character_mismatch: bool,
    /// True if the log file started without an AreaEntered event
    /// (e.g., crash/disconnect caused SWTOR to resume logging without area context)
    pub missing_area: bool,

    // PvP
    /// Local player's "Medals Earned This Match" charges; reset on entering a PvP area
    pub pvp_medals: u32,
    /// The match on this map ended ("Rebirth"): no new PvP encounter starts
    /// until the next AreaEntered (post-match combat would be an empty phantom)
    pub pvp_match_over: bool,

    /// Shields on every target and the current event's absorb credits
    pub shields: crate::encounter::ShieldTracker,
}

/// The instance being played, as its visits in this log have shown it.
#[derive(Debug, Clone)]
struct LiveInstance {
    /// Index of the last visit judged
    judged: usize,
    facts: InstanceLineage,
    /// When the instance was first entered (ISO 8601)
    entered: String,
    /// Judged a new instance; its next encounter opens the section
    opens_section: bool,
}

impl Default for SessionCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionCache {
    pub fn new() -> Self {
        let mut cache = Self {
            player: PlayerInfo::default(),
            player_initialized: false,
            current_area: AreaInfo::default(),
            current: CombatEncounter::new(0),
            previous: None,
            next_encounter_id: 0,
            encounter_history: EncounterHistory::new(),
            boss_definitions: Arc::new(Vec::new()),
            timer_start: None,
            combat_end: None,
            timer_start_fired: false,
            timer_starts: Vec::new(),
            visits: Vec::new(),
            roaming: None,
            areas_seen: Vec::new(),
            resumed_from: None,
            lineage: None,
            instance_reset: false,
            player_disciplines: HashMap::new(),
            inferred_discipline_eviction_pending: false,
            character_mismatch: false,
            missing_area: false,
            pvp_medals: 0,
            pvp_match_over: false,
            shields: Default::default(),
        };
        cache.current = cache.new_encounter(HashbrownSet::new());
        cache
    }

    // --- Encounter Management ---

    /// Finalize the current encounter and add it to history (if it had combat)
    pub fn finalize_current_encounter(&mut self) {
        let encounter = &self.current;
        if encounter.lifecycle.state == EncounterState::NotStarted {
            return;
        }

        // Kills identify the instance: trash and a killed boss never come
        // back without a reset (a wiped boss does; adds are shared between fights)
        let visit_idx = self
            .visits
            .iter()
            .rposition(|v| Some(v.area_id) == encounter.ident.area_id);
        let is_boss = encounter.active_boss_idx().is_some();
        if (!is_boss || determine_success(encounter))
            && let Some(idx) = visit_idx
        {
            let visit = &mut self.visits[idx];
            let killed = if is_boss { &mut visit.bosses } else { &mut visit.trash };
            for npc in encounter
                .roster
                .npcs
                .values()
                .filter(|n| n.is_dead && n.entity_type == EntityType::Npc && n.is_boss == is_boss)
            {
                if !killed.contains(&npc.class_id) {
                    killed.push(npc.class_id);
                }
            }
        }

        let mut new_instance = false;
        if let Some(idx) = visit_idx {
            Self::judge_visit(&self.visits, &mut self.lineage, &mut self.instance_reset, idx);
            if let Some(live) = &mut self.lineage {
                new_instance = std::mem::take(&mut live.opens_section);
            }
        }

        if let Some(summary) = create_encounter_summary(
            encounter,
            &self.current_area,
            &mut self.encounter_history,
            &self.player_disciplines,
            self.player.id,
            new_instance,
            visit_idx.and(self.lineage.as_ref()).map(|live| live.entered.as_str()),
        ) {
            if summary.success
                && summary.boss_name.is_some()
                && let Some(live) = &mut self.lineage
            {
                live.facts.record_kill(summary.encounter_type == PhaseType::Flashpoint);
            }
            self.encounter_history.add(summary);
        }
    }

    /// Judge a visit once: a return to the instance being played continues
    /// it, a reset replaces it. Later calls for the same visit only fold in
    /// what it has shown since.
    fn judge_visit(
        visits: &[InstanceVisit],
        lineage: &mut Option<LiveInstance>,
        instance_reset: &mut bool,
        idx: usize,
    ) {
        let visit = &visits[idx];
        match lineage {
            Some(live) if visits[live.judged].area_id == visit.area_id => {
                if live.judged != idx {
                    let evidence = visit.prefix != 0 && live.facts.prefix != 0;
                    // Only newer NPCs on the same process and nothing dead yet:
                    // a reset would show as something dying again, so wait for it
                    if evidence
                        && visits[live.judged].difficulty_id == visit.difficulty_id
                        && visit.prefix == live.facts.prefix
                        && visit.min_ctr > live.facts.max_ctr
                        && visit.trash.is_empty()
                        && visit.bosses.is_empty()
                    {
                        return;
                    }
                    if evidence
                        && (visits[live.judged].difficulty_id != visit.difficulty_id
                            || !live.facts.continues(visit, true))
                    {
                        live.facts = InstanceLineage::default();
                        live.entered.clone_from(&visit.entered);
                        live.opens_section = true;
                        *instance_reset = true;
                    }
                    live.judged = idx;
                }
                live.facts.absorb(visit);
            }
            // Another area: the area change already starts a section
            lineage => {
                let mut facts = InstanceLineage::default();
                facts.absorb(visit);
                *lineage = Some(LiveInstance {
                    judged: idx,
                    facts,
                    entered: visit.entered.clone(),
                    opens_section: false,
                });
            }
        }
    }

    /// Fold an NPC id into the current visit. An id from another server
    /// process than the instance being played settles the visit on the spot,
    /// without waiting for its first encounter to end.
    pub fn observe_npc(&mut self, log_id: i64) {
        let area = &self.current_area;
        if area.difficulty_id == 0 {
            if let Some(roaming) = self.roaming.as_mut().filter(|r| r.area_id == area.area_id) {
                roaming.observe_npc(log_id);
            }
            return;
        }
        let Some(idx) = self
            .visits
            .len()
            .checked_sub(1)
            .filter(|i| self.visits[*i].area_id == area.area_id)
        else {
            return;
        };
        self.visits[idx].observe_npc(log_id);
        if let Some(live) = &self.lineage
            && live.judged != idx
            && live.facts.prefix != 0
            && live.facts.prefix != self.visits[idx].prefix
        {
            Self::judge_visit(&self.visits, &mut self.lineage, &mut self.instance_reset, idx);
        }
    }

    /// A reset judged since the last call, with the run clock start already
    /// recorded in the new instance (None: its clock has not started).
    pub fn take_instance_reset(&mut self) -> Option<Option<NaiveDateTime>> {
        if !std::mem::take(&mut self.instance_reset) {
            return None;
        }
        let live = self.lineage.as_ref()?;
        let area_id = self.visits[live.judged].area_id;
        Some(
            self.timer_starts
                .iter()
                .find(|t| t.area_id == area_id && t.time >= live.entered)
                .and_then(|t| NaiveDateTime::parse_from_str(&t.time, "%Y-%m-%dT%H:%M:%S").ok()),
        )
    }

    /// Rebuild the instance being played from imported visits and summaries,
    /// so a reset is still recognized after the app restarts mid-run.
    fn restore_lineage(&mut self) {
        let summaries = self.encounter_history.summaries();
        let Some(last) = summaries.last() else { return };
        let (Some(entered), Some(last_start)) = (&last.instance_entered, &last.start_time) else {
            return;
        };
        let Some(first) = self.visits.iter().position(|v| v.entered == *entered) else {
            return;
        };
        let area_id = self.visits[first].area_id;
        let mut live = LiveInstance {
            judged: first,
            facts: InstanceLineage::default(),
            entered: entered.clone(),
            opens_section: false,
        };
        // Visits after the last encounter have not been judged yet
        for (idx, visit) in self.visits.iter().enumerate().skip(first) {
            if visit.area_id == area_id && visit.entered <= *last_start {
                live.facts.absorb(visit);
                live.judged = idx;
            }
        }
        if let Some(kill) = summaries
            .iter()
            .find(|s| s.instance_entered.as_ref() == Some(entered) && s.success && s.boss_name.is_some())
        {
            live.facts.record_kill(kill.encounter_type == PhaseType::Flashpoint);
        }
        self.lineage = Some(live);
    }

    /// Set the next encounter ID (used after importing subprocess results)
    pub fn set_next_encounter_id(&mut self, id: u64) {
        self.next_encounter_id = id;
    }

    /// Evict ability-inferred disciplines (deferred from area change): players
    /// can respec between PvP matches and enemies never emit a correcting
    /// DisciplineChanged, so the next area re-detects from scratch.
    pub fn evict_inferred_disciplines(&mut self) {
        self.inferred_discipline_eviction_pending = false;
        for player in self.player_disciplines.values_mut() {
            if player.discipline_inferred {
                player.discipline_id = 0;
                player.discipline_name.clear();
                player.discipline_inferred = false;
                player.discipline_candidates = 0;
            }
        }
    }

    pub fn push_new_encounter(&mut self) -> u64 {
        // A PvP round keeps the match's running medal count (a round without
        // awards still shows the count carried from earlier rounds)
        let medals = self.pvp_medals;
        let enc = &mut self.current;
        if enc.is_pvp() && enc.lifecycle.state != EncounterState::NotStarted {
            enc.pvp.score.medals = enc.pvp.score.medals.max(medals);
        }

        // Finalize the current encounter before creating a new one
        self.finalize_current_encounter();

        // Collect log_ids of dead NPCs from the outgoing encounter so the next
        // encounter can reject stale registrations for the same NPC instances.
        let dead_npc_ids: HashbrownSet<i64> = self
            .current
            .roster
            .npcs
            .values()
            .filter(|npc| npc.is_dead)
            .map(|npc| npc.log_id)
            .collect();

        let encounter = self.new_encounter(dead_npc_ids);
        let id = encounter.id;
        self.previous = Some(std::mem::replace(&mut self.current, encounter));
        id
    }

    /// A fresh encounter in the current area, with the next id
    fn new_encounter(&mut self, dead_npc_ids: HashbrownSet<i64>) -> CombatEncounter {
        let id = self.next_encounter_id;

        let mut encounter = if self.player_initialized {
            CombatEncounter::with_player(id, self.player.clone())
        } else {
            CombatEncounter::new(id)
        };

        // Carry forward dead NPC log_ids from the prior encounter to prevent
        // stale dead NPCs from being re-registered in rapid encounter transitions
        if !dead_npc_ids.is_empty() {
            tracing::debug!(
                "[ENCOUNTER] Carrying {} dead NPC log_ids from prior encounter into new encounter ID={}",
                dead_npc_ids.len(),
                id
            );
            encounter.roster.set_prior_dead_npcs(dead_npc_ids);
        }

        // Set context from current area (use ID for language independence)
        let difficulty = Difficulty::from_difficulty_id(self.current_area.difficulty_id);
        let difficulty_id = if self.current_area.difficulty_id != 0 {
            Some(self.current_area.difficulty_id)
        } else {
            None
        };
        let difficulty_name = if !self.current_area.difficulty_name.is_empty() {
            Some(self.current_area.difficulty_name.clone())
        } else {
            None
        };
        encounter
            .ident
            .set_difficulty_info(difficulty, difficulty_id, difficulty_name);

        let area_id = if self.current_area.area_id != 0 {
            Some(self.current_area.area_id)
        } else {
            None
        };
        let area_name = if self.current_area.area_name.is_empty() {
            None
        } else {
            Some(self.current_area.area_name.clone())
        };
        let area_entered_line = self.current_area.entered_at_line;
        encounter.ident.set_area(area_id, area_name, area_entered_line);

        // Share boss definitions with the new encounter (Arc clone is cheap)
        encounter
            .ident
            .load_boss_definitions(Arc::clone(&self.boss_definitions));

        tracing::info!(
            "[ENCOUNTER] Creating new encounter ID={}, boss_defs={}",
            id,
            self.boss_definitions.len()
        );

        self.next_encounter_id += 1;
        encounter
    }

    // --- Accessors ---

    pub fn current_encounter(&self) -> &CombatEncounter {
        &self.current
    }

    pub fn current_encounter_mut(&mut self) -> &mut CombatEncounter {
        &mut self.current
    }

    /// The previous encounter, then the current one
    pub fn encounters(&self) -> impl DoubleEndedIterator<Item = &CombatEncounter> {
        self.previous.iter().chain(std::iter::once(&self.current))
    }

    pub fn encounters_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut CombatEncounter> {
        self.previous.iter_mut().chain(std::iter::once(&mut self.current))
    }

    pub fn encounter_by_id(&self, id: u64) -> Option<&CombatEncounter> {
        self.encounters().find(|e| e.id == id)
    }

    pub fn last_combat_encounter(&self) -> Option<&CombatEncounter> {
        self.encounters()
            .rfind(|e| e.lifecycle.state != EncounterState::NotStarted)
    }

    pub fn last_combat_encounter_mut(&mut self) -> Option<&mut CombatEncounter> {
        self.encounters_mut()
            .rfind(|e| e.lifecycle.state != EncounterState::NotStarted)
    }

    /// Returns true if the current encounter is in the PostCombat grace window state.
    /// Used to skip accumulation/time updates for events during the grace window.
    pub fn is_in_grace_window(&self) -> bool {
        matches!(self.current.lifecycle.state, EncounterState::PostCombat { .. })
    }

    // --- Boss Health ---

    /// Get current health of all bosses from the current encounter
    pub fn get_boss_health(&self) -> Vec<OverlayHealthEntry> {
        crate::encounter::roster::boss_health(&self.current, &self.player_disciplines)
    }

    // --- Boss Encounter Management ---

    /// Get the boss definitions (area-scoped)
    pub fn boss_definitions(&self) -> &[LoadedBoss] {
        &self.boss_definitions
    }

    /// Clear boss definitions (e.g., when leaving an instance).
    /// Also clears the global boss registry.
    pub fn clear_boss_definitions(&mut self) {
        clear_boss_registry();
        self.boss_definitions = Arc::new(Vec::new());
        self.timer_start = None;
        self.combat_end = None;
    }

    /// Install an area's bosses and rules in one step. `force` is a user edit
    /// reload: it replaces the running encounter's definitions and keeps a
    /// start that already fired in the same area.
    pub fn install_area_definitions(&mut self, area_id: i64, defs: AreaDefinitions, force: bool) {
        let keep_fired =
            force && self.timer_start_fired && self.timer_start.as_ref().is_some_and(|(id, _)| *id == area_id);
        self.load_boss_definitions(defs.bosses, force);
        self.timer_start = defs.timer_start.map(|t| (area_id, t));
        self.timer_start_fired = keep_fired;
        self.combat_end = defs.combat_end.map(|c| (area_id, c));
    }

    /// When the instance being played was entered (ISO 8601), as the engine
    /// knows it: the lineage's first entry while it is in the current area
    /// and difficulty (a return after zoning out keeps the instance's entry;
    /// a reset not judged yet is corrected by `GameSignal::InstanceReset` at
    /// the first fight), else the current area's entry.
    fn instance_entered(&self) -> Option<String> {
        let area = &self.current_area;
        if let Some(live) = &self.lineage
            && let judged = &self.visits[live.judged]
            && area.difficulty_id != 0
            && judged.area_id == area.area_id
            && judged.difficulty_id == area.difficulty_id
        {
            return Some(live.entered.clone());
        }
        area.entered_at.map(|t| t.format("%Y-%m-%dT%H:%M:%S").to_string())
    }

    /// Start-region crossings recorded in the instance being played
    fn instance_timer_starts(&self) -> impl Iterator<Item = &TimerStart> {
        let area_id = self.current_area.area_id;
        let entered = self.instance_entered();
        self.timer_starts
            .iter()
            .filter(move |t| t.area_id == area_id && entered.as_deref().is_some_and(|e| t.time.as_str() >= e))
    }

    /// After a worker restore: the start already fired when the worker
    /// recorded a crossing in the instance being played, so a restart does
    /// not re-arm it.
    pub fn restore_timer_start_fired(&mut self) {
        let fired = self.instance_timer_starts().next().is_some();
        self.timer_start_fired = fired;
    }

    /// The run clock start of the instance being played, as this log
    /// recorded it: a flashpoint or warzone runs from its entry, an operation
    /// from its start-region crossing, else its first boss pull.
    pub fn recorded_run_start(&self) -> Option<NaiveDateTime> {
        let area = &self.current_area;
        match instance_context(area.area_id, area.difficulty_id).0 {
            InstanceKind::Flashpoint | InstanceKind::Pvp => area.entered_at,
            InstanceKind::Operation => {
                let entered = self.instance_entered()?;
                let pulls = self
                    .encounter_history
                    .summaries()
                    .iter()
                    .filter(|s| s.encounter_type == PhaseType::Raid && s.area_id == area.area_id)
                    .filter_map(|s| s.start_time.as_deref())
                    .filter(|t| *t >= entered.as_str());
                self.instance_timer_starts()
                    .map(|t| t.time.as_str())
                    .chain(pulls)
                    .filter_map(|t| NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S").ok())
                    .min()
            }
            InstanceKind::OpenWorld => None,
        }
    }

    pub fn combat_end(&self) -> Option<&TrashCombatEnd> {
        self.combat_end
            .as_ref()
            .filter(|(area_id, _)| *area_id == self.current_area.area_id)
            .map(|(_, c)| c)
    }

    /// Pending timer start for the current area, if it hasn't fired yet.
    pub fn pending_timer_start(&self) -> Option<&OperationTimerStart> {
        if self.timer_start_fired {
            return None;
        }
        self.timer_start
            .as_ref()
            .filter(|(area_id, _)| *area_id == self.current_area.area_id)
            .map(|(_, t)| t)
    }

    pub fn mark_timer_start_fired(&mut self, at: chrono::NaiveDateTime) {
        self.timer_start_fired = true;
        self.record_timer_start(at);
    }

    /// Record a run clock start for the current area without touching the
    /// region trigger (flashpoints start on entry).
    pub fn record_timer_start(&mut self, at: chrono::NaiveDateTime) {
        self.timer_starts.push(TimerStart {
            area_id: self.current_area.area_id,
            difficulty_id: self.current_area.difficulty_id,
            time: at.format("%Y-%m-%dT%H:%M:%S").to_string(),
        });
    }

    /// Record the area just entered: an instanced one (the entry line
    /// carrying its difficulty) opens a visit, anything else is roaming.
    pub fn enter_area(&mut self, at: chrono::NaiveDateTime, instanced: bool) {
        let at_iso = at.format("%Y-%m-%dT%H:%M:%S").to_string();
        // Any area entry ends the instance stay before it
        if let Some(prev) = self.visits.last_mut()
            && prev.left.is_empty()
        {
            prev.left = at_iso.clone();
        }
        let area = &self.current_area;
        let visit = InstanceVisit {
            area_id: area.area_id,
            difficulty_id: if instanced { area.difficulty_id } else { 0 },
            entered: at_iso,
            area_name: area.area_name.clone(),
            difficulty: if instanced {
                area.difficulty_name.clone()
            } else {
                String::new()
            },
            server: area.server.clone(),
            ..Default::default()
        };
        if !self
            .areas_seen
            .iter()
            .any(|a| a.area_id == visit.area_id && a.difficulty_id == visit.difficulty_id)
        {
            self.areas_seen.push(AreaSeen {
                area_id: visit.area_id,
                area_name: visit.area_name.clone(),
                difficulty_id: visit.difficulty_id,
                difficulty: visit.difficulty.clone(),
            });
        }
        if instanced {
            self.roaming = None;
            self.visits.push(visit);
        } else {
            self.roaming = Some(visit);
        }
    }

    /// What the pull history records about this log's start and end.
    pub fn continuity(&self) -> LogContinuity {
        LogContinuity {
            mid_start: self.missing_area || self.resumed_from.is_some(),
            resumed_from: self.resumed_from.clone(),
            roaming: self.roaming.clone(),
        }
    }

    /// Load boss definitions for the current area.
    /// Replaces any existing definitions and registers HP overlay entities.
    /// Also updates the current encounter with the new definitions.
    ///
    /// When `force` is true, the current encounter's definitions are always replaced
    /// (used during hot-reload so that phases, counters, etc. are updated immediately).
    /// When `force` is false, the current encounter is only updated if it has no
    /// definitions yet OR if the encounter hasn't started combat yet.
    /// This avoids clobbering mid-fight definitions (e.g., player dies and revives in
    /// another area) while ensuring area transitions between two defined areas (e.g.,
    /// Dread Fortress → Scum and Villainy) correctly update the pre-combat encounter
    /// with fresh definitions.
    pub fn load_boss_definitions(&mut self, definitions: Vec<LoadedBoss>, force: bool) {
        // Register HP overlay entities for name lookup, and every entity's boss flag
        for def in &definitions {
            for entity in &def.entities {
                for &npc_id in &entity.ids {
                    register_defined_entity(npc_id, entity.is_boss);
                }
            }
            for entity in def.hp_overlay_entities() {
                for &npc_id in &entity.ids {
                    register_hp_overlay_entity(npc_id, &entity.name);
                }
            }
        }
        let definitions = Arc::new(definitions);
        self.boss_definitions = Arc::clone(&definitions);

        // Share definitions with current encounter (Arc clone is cheap)
        // Safe to update when:
        // - force=true: hot-reload, always replace
        // - encounter has no definitions yet: first load for this encounter
        // - encounter hasn't started combat: stale definitions from a prior area
        //   can be safely replaced (no active boss fight to disrupt)
        // NOT safe to update when encounter is InCombat/PostCombat with existing
        // definitions (e.g., player died and revived in another area mid-fight)
        let enc = &mut self.current;
        if force || enc.boss_definitions().is_empty() || enc.lifecycle.state == EncounterState::NotStarted {
            enc.ident.load_boss_definitions(definitions);
        }
    }

    /// Get the currently active boss encounter definition (if any).
    pub fn active_boss_definition(&self) -> Option<&LoadedBoss> {
        self.current.active_boss_definition()
    }

    // --- IPC Methods ---

    /// Create a ParseWorkerOutput from current cache state.
    ///
    /// Used by parse-worker to serialize state for the main app.
    pub fn to_worker_output(&self, end_pos: u64, line_count: u64, event_count: usize) -> ParseWorkerOutput {
        ParseWorkerOutput {
            end_pos,
            line_count,
            event_count,
            encounter_count: self.encounter_history.summaries().len(),
            encounters: self.encounter_history.summaries().to_vec(),
            player: WorkerPlayerInfo::from_player(&self.player),
            area: WorkerAreaInfo::from_area(&self.current_area),
            player_disciplines: self
                .player_disciplines
                .values()
                .map(WorkerPlayerDiscipline::from_player)
                .collect(),
            character_mismatch: self.character_mismatch,
            missing_area: self.missing_area,
            timer_starts: self.timer_starts.clone(),
            visits: self.visits.clone(),
            continuity: self.continuity(),
            areas_seen: self.areas_seen.clone(),
            elapsed_ms: 0, // Filled in by caller
        }
    }

    /// Restore cache state from ParseWorkerOutput.
    ///
    /// Used by the app to import state from parse-worker subprocess.
    ///
    /// Restores:
    /// - player info
    /// - area info  
    /// - player_disciplines
    /// - encounter_history
    ///
    /// Does NOT handle:
    /// - byte/line position (caller must set session.current_byte and session.current_line)
    /// - encounter creation (caller handles based on filesystem state)
    /// - boss definition loading (caller handles based on area_id)
    ///
    /// Returns the number of area generations (phase boundaries) for restore_generation().
    pub fn restore_from_worker_output(&mut self, output: &ParseWorkerOutput) -> u64 {
        // Import player info
        let has_player = output.player.apply_to(&mut self.player);
        if has_player {
            self.player_initialized = true;
        }

        // Import area info
        output.area.apply_to(&mut self.current_area);

        // Import player disciplines
        for disc in &output.player_disciplines {
            self.player_disciplines.insert(disc.entity_id, disc.to_player_info());
        }

        // Count generations before consuming encounters
        let generation_count = output.encounters.iter().filter(|e| e.is_phase_start).count() as u64;

        // Import encounter summaries
        for summary in &output.encounters {
            self.encounter_history.add(summary.clone());
        }
        self.timer_starts.extend(output.timer_starts.iter().cloned());
        self.visits.extend(output.visits.iter().cloned());
        self.roaming.clone_from(&output.continuity.roaming);
        self.resumed_from.clone_from(&output.continuity.resumed_from);
        self.areas_seen.clone_from(&output.areas_seen);
        self.restore_lineage();

        // Restore generation counter to prevent raid splitting
        if generation_count > 0 {
            self.encounter_history.restore_generation(generation_count);
        }

        // Rebuild pull counts from imported encounter names
        self.encounter_history.rebuild_pull_counts();

        // Restore area generation counter
        self.current_area.generation = generation_count;

        // Restore log file corruption flags
        if output.character_mismatch {
            self.character_mismatch = true;
        }
        if output.missing_area {
            self.missing_area = true;
        }

        generation_count
    }
}

#[cfg(test)]
#[path = "cache_tests.rs"]
mod tests;
