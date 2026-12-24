use std::path::Path;

use baras_types::history::{AreaSeen, InstanceVisit, LogContinuity, TimerStart};

use super::Engine;
use crate::context::{GameTime, resolve};
use crate::dsl::{BossEncounterDefinition, LoadedBoss};
use crate::encounter::roster::PlayerInfo;
use crate::encounter::summary::EncounterSummary;
use crate::encounter::{AbsorbShield, PlayerGear};
use crate::game_data::{Difficulty, Discipline};
use crate::history::LogHistory;
use crate::state::info::AreaInfo;
use crate::state::ipc::{ParseWorkerOutput, WorkerPlayerDiscipline};

/// A player as the whole log knows them. A fight has more: `FightView::player_states`
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerView<'a> {
    pub id: i64,
    pub name: &'a str,
    /// The game's id; 0 until logged
    pub class_id: i64,
    /// In the game's language; empty until logged
    pub class_name: &'a str,
    pub discipline: Option<Discipline>,
    /// Also for one newer than this version. 0 until logged
    pub discipline_id: i64,
    /// In the game's language; empty until logged
    pub discipline_name: &'a str,
    /// Worked out from an ability they used: the log names only the group's
    pub discipline_inferred: bool,
    /// As last logged
    pub gear: PlayerGear,
    pub hp: i32,
    pub max_hp: i32,
    pub last_seen_at: Option<GameTime>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AreaView<'a> {
    pub id: i64,
    /// In the game's language
    pub name: &'a str,
    /// None in the open world and in PvP
    pub difficulty: Option<Difficulty>,
    /// 0 without one
    pub difficulty_id: i64,
    /// In the game's language; empty without one
    pub difficulty_name: &'a str,
    /// e.g. `he3000`, see `game_data::server_name`
    pub server: &'a str,
    pub entered_at: Option<GameTime>,
    /// Number of the log line that says so
    pub entered_at_line: Option<u64>,
}

impl<'a> PlayerView<'a> {
    /// `seen`: the registry's entry, which has what changes with every line
    fn new(player: &'a PlayerInfo, seen: Option<&'a PlayerInfo>) -> Self {
        let seen = seen.unwrap_or(player);
        Self {
            id: player.id,
            name: resolve(player.name),
            class_id: player.class_id,
            class_name: &player.class_name,
            discipline: Discipline::from_guid(player.discipline_id),
            discipline_id: player.discipline_id,
            discipline_name: &player.discipline_name,
            discipline_inferred: player.discipline_inferred,
            gear: seen.gear,
            hp: seen.current_hp,
            max_hp: seen.max_hp,
            last_seen_at: seen.last_seen_at.map(GameTime::from_log),
        }
    }
}

impl<'a> AreaView<'a> {
    pub(super) fn new(area: &'a AreaInfo) -> Self {
        Self {
            id: area.area_id,
            name: &area.area_name,
            difficulty: Difficulty::from_difficulty_id(area.difficulty_id),
            difficulty_id: area.difficulty_id,
            difficulty_name: &area.difficulty_name,
            server: &area.server,
            entered_at: area.entered_at.map(GameTime::from_log),
            entered_at_line: area.entered_at_line,
        }
    }
}

/// What is known of the log as a whole
impl Engine {
    // ─── Players ────────────────────────────────────────────────────────────

    /// Who logs; None until the log shows it. Their class and discipline can come later: `player_confirmed`
    pub fn player(&self) -> Option<PlayerView<'_>> {
        let player = &self.cache.player;
        (player.id != 0).then(|| PlayerView::new(player, self.cache.player_disciplines.get(&player.id)))
    }

    /// Whether the log has named the class and discipline of who logs
    pub fn player_confirmed(&self) -> bool {
        self.cache.player_initialized
    }

    pub fn player_info(&self, id: i64) -> Option<PlayerView<'_>> {
        self.cache
            .player_disciplines
            .get(&id)
            .map(|player| PlayerView::new(player, None))
    }

    /// Everybody whose class or discipline the log has shown, by id
    pub fn known_players(&self) -> Vec<PlayerView<'_>> {
        let known = self.cache.player_disciplines.values();
        let mut players: Vec<_> = known.map(|player| PlayerView::new(player, None)).collect();
        players.sort_unstable_by_key(|player| player.id);
        players
    }

    /// Of any player, companion or NPC of this fight, the one before it, or `known_players`
    pub fn entity_name(&self, id: i64) -> Option<&str> {
        self.cache
            .encounters()
            .rev()
            .find_map(|encounter| encounter.roster.get_entity_name(id))
            .or_else(|| self.cache.player_disciplines.get(&id).map(|player| player.name))
            .map(resolve)
    }

    /// On anybody, inside and outside of fights
    pub fn absorb_shields(&self) -> impl Iterator<Item = AbsorbShield> {
        self.clock
            .now()
            .into_iter()
            .flat_map(move |now| self.cache.shields.active(now))
    }

    // ─── Areas ──────────────────────────────────────────────────────────────

    /// None until the log has said it
    pub fn area(&self) -> Option<AreaView<'_>> {
        let area = &self.cache.current_area;
        (area.area_id != 0).then(|| AreaView::new(area))
    }

    /// The definitions loaded. An area without any keeps those of the one before: `area_bosses` asks for one area
    pub fn bosses(&self) -> &[LoadedBoss] {
        self.cache.boss_definitions()
    }

    /// By its id, as in `GameSignal::BossEncounterDetected`
    pub fn boss_definition(&self, id: &str) -> Option<&BossEncounterDefinition> {
        self.cache
            .encounters()
            .rev()
            .flat_map(|encounter| encounter.boss_definitions())
            .chain(self.cache.boss_definitions())
            .map(|boss| &boss.def)
            .find(|def| def.id == id)
    }

    /// When the run going on began: at the entry, or for an operation at its start region, else its first boss pull
    pub fn run_started_at(&self) -> Option<GameTime> {
        self.cache.recorded_run_start().map(GameTime::from_log)
    }

    /// Start regions crossed
    pub fn run_starts(&self) -> &[TimerStart] {
        &self.cache.timer_starts
    }

    /// Entries into instances
    pub fn visits(&self) -> &[InstanceVisit] {
        &self.cache.visits
    }

    /// Each area and difficulty once
    pub fn areas_seen(&self) -> &[AreaSeen] {
        &self.cache.areas_seen
    }

    // ─── The log ────────────────────────────────────────────────────────────

    /// How it hangs together with the log before it
    pub fn continuity(&self) -> LogContinuity {
        self.cache.continuity()
    }

    /// Another character logged into the same file
    pub fn character_mismatch(&self) -> bool {
        self.cache.character_mismatch
    }

    /// It began without saying where the player is
    pub fn missing_area(&self) -> bool {
        self.cache.missing_area
    }

    /// The PvP match is decided, and the player has not left yet
    pub fn pvp_match_over(&self) -> bool {
        self.cache.pvp_match_over
    }

    /// Of the fight going on, else of the next one
    pub fn encounter_id(&self) -> u64 {
        self.cache.current_encounter().id
    }

    /// What the history keeps of the log at `path`. None for a path that is no file's
    pub fn log_history(&self, path: &Path) -> Option<LogHistory> {
        let cache = &self.cache;
        let character = cache.player_initialized.then(|| resolve(cache.player.name).to_string());
        LogHistory::from_summaries(
            path,
            character.filter(|name| !name.is_empty()),
            cache
                .player_disciplines
                .get(&cache.player.id)
                .map(WorkerPlayerDiscipline::from_player),
            self.fights(),
            &cache.timer_starts,
            &cache.visits,
            cache.continuity(),
            &cache.areas_seen,
        )
    }

    /// Returns false for a fight that is not among `fights`
    pub fn set_parsely_link(&mut self, encounter_id: u64, link: String) -> bool {
        self.cache.encounter_history.set_parsely_link(encounter_id, link)
    }

    /// For the fights without one, after the log was read again. Returns how many were set
    pub fn restore_parsely_links(&mut self, link_for: impl Fn(&EncounterSummary) -> Option<String>) -> usize {
        self.cache.encounter_history.restore_parsely_links(link_for)
    }

    /// Without a checkpoint
    #[doc(hidden)]
    pub fn worker_output(&self, event_count: usize) -> ParseWorkerOutput {
        self.cache.to_worker_output(event_count)
    }
}
