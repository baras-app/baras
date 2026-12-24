use std::collections::BTreeMap;

use baras_types::history::{BossHpRecord, PhaseRef, PullDeath, PullEnd, PullProgress};
use hashbrown::{HashMap, HashSet};
use serde::{Deserialize, Serialize};

use super::CombatEncounter;
use super::PhaseType;
use super::PvpOutcome;
use super::challenges::occurrence_summary::{ChallengeOccurrenceSummary, player_summaries, rate};
use super::lifecycle::EndReason;
use super::metrics::PlayerMetrics;
use super::roster::PlayerInfo;
use crate::combat_log::EntityType;
use crate::context::{ChallengeColumns, resolve};
use crate::debug_log;
use crate::game_data::{
    BossInfo, ContentType, Difficulty, PvpAreaKind, is_pvp_area, lookup_boss, pvp_area_kind, pvp_match_label,
};
use crate::state::info::AreaInfo;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChallengeSummary {
    pub name: String,
    pub metric: String,
    pub total_value: i64,
    pub event_count: u32,
    pub duration_secs: f32,
    pub per_second: Option<f32>,
    pub by_player: Vec<ChallengePlayerSummary>,
    #[serde(default)]
    pub columns: String,
    /// None = use overlay default
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 4]>,
    /// Per-occurrence challenges only
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrences: Vec<ChallengeOccurrenceSummary>,
    #[serde(default = "crate::serde_defaults::default_true")]
    pub personal_best: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsely: Option<String>,
}

impl ChallengeSummary {
    /// Unknown names fall back to the default
    pub fn columns(&self) -> ChallengeColumns {
        match self.columns.as_str() {
            "TotalPercent" => ChallengeColumns::TotalPercent,
            "TotalPerSecond" => ChallengeColumns::TotalPerSecond,
            "PerSecondPercent" => ChallengeColumns::PerSecondPercent,
            "TotalOnly" => ChallengeColumns::TotalOnly,
            "PerSecondOnly" => ChallengeColumns::PerSecondOnly,
            "PercentOnly" => ChallengeColumns::PercentOnly,
            _ => ChallengeColumns::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChallengePlayerSummary {
    pub entity_id: i64,
    pub name: String,
    pub value: i64,
    pub percent: f32,
    pub per_second: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EncounterSummary {
    pub encounter_id: u64,
    pub display_name: String,
    pub encounter_type: PhaseType,
    /// ISO 8601
    pub start_time: Option<String>,
    /// ISO 8601
    pub end_time: Option<String>,
    pub duration_seconds: i64,
    /// Same span to the millisecond (0 in summaries saved before it existed)
    #[serde(default)]
    pub duration_ms: i64,
    pub success: bool,
    /// Inferred from faction deaths (None for non-arena encounters)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvp_outcome: Option<PvpOutcome>,
    /// 8-player warzone matches (metric overlays hide totals)
    #[serde(default)]
    pub is_warzone: bool,
    #[serde(default)]
    pub pvp_match_end: bool,
    /// PvP only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvp_score: Option<super::PvpScore>,
    /// Rate = encounter-wide DTPS here
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub incoming_damage: Vec<super::metrics::IncomingDamageRow>,
    pub area_name: String,
    /// 0 when unknown
    #[serde(default)]
    pub area_id: i64,
    /// e.g. `he3000`
    #[serde(default)]
    pub server: String,
    pub difficulty: Option<String>,
    /// The name is in the game's language, this is not
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difficulty_id: Option<i64>,
    pub boss_name: Option<String>,
    /// Definition id; None without one (trash, world bosses)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_id: Option<String>,
    /// As the fight closed; one that never changed is absent
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, u32>,
    pub player_metrics: Vec<PlayerMetrics>,
    /// Area change
    pub is_phase_start: bool,
    /// ISO 8601; None in the open world. The section's time-in-instance counts from it.
    #[serde(default)]
    pub instance_entered: Option<String>,
    pub npc_names: Vec<String>,

    // ─── Line Number Tracking (for per-encounter Parsely uploads) ────────────
    pub area_entered_line: Option<u64>,
    /// After the previous encounter ended
    pub event_start_line: Option<u64>,
    /// Includes grace period
    pub event_end_line: Option<u64>,

    // ─── Challenge Results ────────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub challenges: Vec<ChallengeSummary>,

    // ─── Parsely Integration ─────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsely_link: Option<String>,
    /// `{boss}/{mode}/{size}`; None when the boss or difficulty isn't rated
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsely_rating: Option<String>,

    /// Dummy parses only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dummy_hp: Option<i64>,

    // ─── Pull Progress (History tab) ─────────────────────────────────────────
    /// None for PvP, dummies and unknown bosses
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<PullProgress>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deaths: Vec<PullDeath>,
    #[serde(default)]
    pub raid_size: u8,
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub unexplained_deaths_are_stuck: bool,
    #[serde(default)]
    pub end_reason: PullEnd,
    /// Combat never exited before the log ended (truncated / still writing)
    #[serde(default)]
    pub partial: bool,
}

/// "Tatooine - 3"
pub fn open_world_name(area_name: &str, count: u32) -> String {
    let area = if area_name.is_empty() { "Open World" } else { area_name };
    format!("{area} - {count}")
}

#[derive(Debug, Clone, Default)]
pub struct EncounterHistory {
    summaries: Vec<EncounterSummary>,
    boss_pull_counts: HashMap<String, u32>,
    trash_pull_count: u32,
    /// From AreaInfo; detects phase boundaries, including re-entering the same area.
    current_generation: Option<u64>,
}

impl EncounterHistory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, summary: EncounterSummary) {
        self.summaries.push(summary);
    }

    pub fn summaries(&self) -> &[EncounterSummary] {
        &self.summaries
    }

    /// From the user's library metadata, after a re-parse. Returns how many were set.
    pub fn restore_parsely_links(&mut self, link_for: impl Fn(&EncounterSummary) -> Option<String>) -> usize {
        let mut n = 0;
        for s in self.summaries.iter_mut().filter(|s| s.parsely_link.is_none()) {
            if let Some(link) = link_for(s) {
                s.parsely_link = Some(link);
                n += 1;
            }
        }
        n
    }

    pub fn set_parsely_link(&mut self, encounter_id: u64, link: String) -> bool {
        if let Some(summary) = self.summaries.iter_mut().find(|s| s.encounter_id == encounter_id) {
            summary.parsely_link = Some(link);
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.summaries.clear();
        self.boss_pull_counts.clear();
        self.trash_pull_count = 0;
        self.current_generation = None;
    }

    /// Without resetting pull counts: imported subprocess encounter names already reflect them.
    pub(crate) fn restore_generation(&mut self, generation: u64) {
        self.current_generation = Some(generation);
    }

    /// From names like "Boss - 3" or "Raid Trash 5", so live encounters continue the numbering. Only the current
    /// phase counts (pull counts reset on area change).
    pub(crate) fn rebuild_pull_counts(&mut self) {
        self.trash_pull_count = 0;
        self.boss_pull_counts.clear();

        let last_phase_start_idx = self
            .summaries
            .iter()
            .enumerate()
            .rev()
            .find(|(_, s)| s.is_phase_start)
            .map(|(idx, _)| idx);

        let encounters_to_count = if let Some(start_idx) = last_phase_start_idx {
            &self.summaries[start_idx..]
        } else {
            &self.summaries[..]
        };

        for summary in encounters_to_count {
            if let Some(ref boss_name) = summary.boss_name {
                if let Some(count_str) = summary.display_name.rsplit(" - ").next()
                    && let Ok(count) = count_str.parse::<u32>()
                {
                    let current = self.boss_pull_counts.get(boss_name).copied().unwrap_or(0);
                    self.boss_pull_counts.insert(boss_name.clone(), current.max(count));
                }
            } else {
                if let Some(count_str) = summary.display_name.rsplit(' ').next()
                    && let Ok(count) = count_str.parse::<u32>()
                {
                    self.trash_pull_count = self.trash_pull_count.max(count);
                }
            }
        }
    }

    pub(crate) fn generate_name(
        &mut self,
        encounter_type: PhaseType,
        boss_name: Option<&str>,
        area_id: i64,
        area_name: &str,
    ) -> String {
        match (encounter_type, boss_name) {
            (_, Some(name)) => {
                let count = self.boss_pull_counts.entry(name.to_string()).or_insert(0);
                *count += 1;
                format!("{} - {}", name, count)
            }
            (PhaseType::Raid, None) => {
                self.trash_pull_count += 1;
                format!("Raid Trash {}", self.trash_pull_count)
            }
            (PhaseType::Flashpoint, None) => {
                self.trash_pull_count += 1;
                format!("Flashpoint Trash {}", self.trash_pull_count)
            }
            (PhaseType::DummyParse, None) => {
                self.trash_pull_count += 1;
                format!("Dummy Parse {}", self.trash_pull_count)
            }
            (PhaseType::PvP, None) => {
                self.trash_pull_count += 1;
                format!("{} - {}", pvp_match_label(area_id), self.trash_pull_count)
            }
            (PhaseType::OpenWorld, None) => {
                self.trash_pull_count += 1;
                open_world_name(area_name, self.trash_pull_count)
            }
        }
    }

    /// For live overlay display before the encounter is finalized.
    pub fn peek_pull_count(&self, boss_name: &str) -> u32 {
        self.boss_pull_counts.get(boss_name).copied().unwrap_or(0) + 1
    }

    pub fn peek_trash_count(&self) -> u32 {
        self.trash_pull_count + 1
    }
}

/// By difficulty ID, with training dummy override
pub fn classify_encounter(
    encounter: &CombatEncounter,
    area_id: i64,
    difficulty_id: i64,
) -> (PhaseType, Option<&'static BossInfo>) {
    // Primary boss: sorted by first_seen_at
    let boss_info = if encounter.roster.npcs.values().any(|v| v.is_boss) {
        let mut boss_npcs: Vec<_> = encounter
            .roster
            .npcs
            .values()
            .filter_map(|npc| lookup_boss(npc.class_id).map(|info| (npc, info)))
            .collect();
        boss_npcs.sort_by_key(|(npc, _)| npc.first_seen_at);
        boss_npcs.first().map(|(_, info)| *info)
    } else {
        None
    };

    // Training dummy overrides all other classification
    if let Some(info) = boss_info
        && info.content_type == ContentType::TrainingDummy
    {
        return (PhaseType::DummyParse, Some(info));
    }
    if let Some(def) = encounter.active_boss_definition()
        && def.area_type == crate::dsl::AreaType::TrainingDummy
    {
        return (PhaseType::DummyParse, boss_info);
    }

    if is_pvp_area(area_id) {
        return (PhaseType::PvP, boss_info);
    }

    let phase = if let Some(difficulty) = Difficulty::from_difficulty_id(difficulty_id) {
        match difficulty.group_size() {
            8 | 16 => PhaseType::Raid,
            4 => PhaseType::Flashpoint,
            _ => PhaseType::OpenWorld,
        }
    } else {
        PhaseType::OpenWorld
    };

    (phase, boss_info)
}

pub const DUMMY_RATING_PATH: &str = "operations-dummy";

pub(crate) fn create_encounter_summary(
    encounter: &CombatEncounter,
    area: &AreaInfo,
    history: &mut EncounterHistory,
    player_disciplines: &HashMap<i64, PlayerInfo>,
    local_player_id: i64,
    // The first encounter in a different server instance of its area (a reset), per the NPC ids of its visit
    new_instance: bool,
    instance_entered: Option<&str>,
) -> Option<EncounterSummary> {
    let combat_start = encounter.lifecycle.enter_combat_time;
    let end_time = encounter
        .lifecycle
        .effective_end_time()
        .or(encounter.lifecycle.last_damage_time)
        .unwrap_or(combat_start?);
    let player_states: Vec<String> = encounter
        .roster
        .players
        .values()
        .map(|p| {
            let in_combat = combat_start.is_none_or(|start| p.last_seen_at.is_some_and(|seen| seen >= start));
            format!("{}:dead={},in_combat={}", resolve(p.name), p.is_dead, in_combat)
        })
        .collect();
    debug_log!(
        "create_encounter_summary: all_dead={}, players={}, states=[{}]",
        encounter.roster.all_players_dead,
        encounter.roster.players.len(),
        player_states.join(", ")
    );

    // The area where the fight took place, not where the player ended up
    let area_id_for_classification = encounter.ident.area_id.unwrap_or(area.area_id);
    let difficulty_id_for_classification = encounter.ident.difficulty_id.unwrap_or(area.difficulty_id);
    let encounter_area_name = encounter
        .ident
        .area_name
        .clone()
        .unwrap_or_else(|| area.area_name.clone());

    // Line of the AreaEntered this encounter belongs to (Parsely uploads, PvP match disambiguation); the encounter's
    // own even if the player exited elsewhere
    let area_entered_line = encounter.ident.area_entered_line.or(area.entered_at_line);

    // A new section on area change or a reset instance, not when the player briefly leaves and returns. PvP: every
    // zone-in is a separate match, so back-to-back queues into the same map start a new section.
    let is_phase_start = history
        .summaries()
        .last()
        .map(|last| {
            last.area_name != encounter_area_name
                || new_instance
                || (is_pvp_area(area_id_for_classification) && last.area_entered_line != area_entered_line)
        })
        .unwrap_or(true);

    if is_phase_start {
        history.boss_pull_counts.clear();
        history.trash_pull_count = 0;
    }

    let (encounter_type, boss_info) =
        classify_encounter(encounter, area_id_for_classification, difficulty_id_for_classification);

    let parsely_rating = encounter
        .active_boss_definition()
        .and_then(|def| def.parsely_slug.as_deref())
        .zip(Difficulty::from_difficulty_id(difficulty_id_for_classification))
        .map(|(slug, d)| d.parsely_rating_path(slug))
        // Operations dummy parses share one table whatever area the dummy stands in
        .or_else(|| {
            (encounter_type == PhaseType::DummyParse && encounter.roster.training_dummies().next().is_some())
                .then(|| DUMMY_RATING_PATH.to_string())
        })
        .filter(|_| {
            encounter
                .lifecycle
                .enter_combat_time
                .is_some_and(|t| crate::game_data::is_live_patch(&t.format("%Y-%m-%dT%H:%M").to_string()))
        });

    // Prefer the active definition, so non-boss trigger entities classify the encounter
    let boss_name = encounter
        .active_boss_definition()
        .map(|def| def.name.clone())
        .or_else(|| {
            // Only fall back to hardcoded data if a boss NPC was actually seen
            if encounter.roster.npcs.values().any(|v| v.is_boss) {
                boss_info.map(|b| b.boss.to_string())
            } else {
                None
            }
        });

    let display_name = history.generate_name(
        encounter_type,
        boss_name.as_deref(),
        area_id_for_classification,
        &encounter_area_name,
    );

    let combat_start = encounter.lifecycle.enter_combat_time;
    let is_pvp = is_pvp_area(area_id_for_classification);
    let player_metrics: Vec<PlayerMetrics> =
        super::metrics::calculate_entity_metrics(encounter, player_disciplines, end_time)
            .unwrap_or_default()
            .into_iter()
            .filter(|m| {
                if m.entity_type == EntityType::Npc {
                    return false;
                }
                // Players not seen during combat (character switches)
                encounter
                    .roster
                    .players
                    .get(&m.entity_id)
                    .is_some_and(|p| combat_start.is_none_or(|start| p.last_seen_at.is_some_and(|seen| seen >= start)))
            })
            .map(|m| {
                let mut pm = m.to_player_metrics();
                // Drives the friendly/enemy overlay split when this summary hydrates CombatData
                if is_pvp {
                    pm.pvp_faction = encounter.pvp.factions.faction_of(pm.entity_id, local_player_id);
                }
                pm
            })
            .collect();

    let duration_seconds = encounter.lifecycle.duration_seconds(end_time).unwrap_or(0);

    // The live sliding window is meaningless once the fight is over: rate becomes encounter-wide DTPS per source
    let mut incoming_damage: Vec<super::metrics::IncomingDamageRow> = encounter
        .metrics
        .incoming_damage
        .totals()
        .iter()
        .filter_map(|(&id, &total)| {
            let name = encounter.roster.get_entity_name(id)?;
            Some(super::metrics::IncomingDamageRow {
                entity_id: id,
                name: resolve(name).to_string(),
                rate: total / duration_seconds.max(1),
                total,
            })
        })
        .collect();
    incoming_damage.sort_by_key(|x| (std::cmp::Reverse(x.total), x.entity_id));

    let difficulty = encounter.ident.difficulty_name.clone().or_else(|| {
        if area.difficulty_name.is_empty() {
            None
        } else {
            Some(area.difficulty_name.clone())
        }
    });

    // Companions are friendly NPCs, not enemies; counts shown only if > 1
    let mut npc_counts: HashMap<String, u32> = HashMap::new();
    for npc in encounter.roster.npcs.values() {
        if npc.entity_type != EntityType::Companion {
            *npc_counts.entry(resolve(npc.name).to_string()).or_insert(0) += 1;
        }
    }
    let mut npc_names: Vec<String> = npc_counts
        .into_iter()
        .map(|(name, count)| {
            if count > 1 {
                format!("{} ({})", name, count)
            } else {
                name
            }
        })
        .collect();
    npc_names.sort();

    // Parsely rates a challenge on the boss's top tier only: lower tiers keep it unrated
    let challenge_defs = encounter.challenges.definitions();
    let top_tier = encounter
        .active_boss_definition()
        .zip(Difficulty::from_difficulty_id(difficulty_id_for_classification))
        .is_some_and(|(def, d)| d.is_top_tier_of(&def.difficulties));
    let challenges: Vec<ChallengeSummary> = encounter
        .challenges
        .snapshot()
        .into_iter()
        .filter(|val| val.event_count > 0)
        .map(|val| {
            let challenge_duration = val.duration_secs.max(1.0);
            let name_of = |entity_id: i64| {
                encounter
                    .roster
                    .players
                    .get(&entity_id)
                    .map(|p| resolve(p.name).to_string())
                    .unwrap_or_else(|| format!("Player {}", entity_id))
            };
            let def = challenge_defs.iter().find(|d| d.id == val.id);
            ChallengeSummary {
                name: val.name,
                metric: def
                    .map(|d| format!("{:?}", d.metric))
                    .unwrap_or_else(|| format!("{:?}", val.columns)),
                personal_best: def.is_none_or(|d| d.personal_best),
                parsely: def.and_then(|d| d.parsely.clone()).filter(|_| top_tier),
                total_value: val.value,
                event_count: val.event_count,
                duration_secs: challenge_duration,
                per_second: rate(val.value, challenge_duration),
                by_player: player_summaries(&val.by_player, val.value, challenge_duration, name_of),
                occurrences: val
                    .occurrences
                    .iter()
                    .map(|o| ChallengeOccurrenceSummary::new(o, name_of))
                    .collect(),
                columns: format!("{:?}", val.columns),
                color: val.color,
            }
        })
        .collect();

    let progress = encounter.active_boss_definition().map(|def| {
        let boss_ids: HashSet<i64> = def
            .entities
            .iter()
            .filter(|e| e.is_boss)
            .flat_map(|e| e.ids.iter().copied())
            .collect();
        let mut boss_npcs: Vec<_> = encounter
            .roster
            .npcs
            .values()
            .filter(|n| n.max_hp > 0 && boss_ids.contains(&n.class_id))
            .collect();
        boss_npcs.sort_by(|a, b| {
            a.lowest_hp_pct
                .total_cmp(&b.lowest_hp_pct)
                .then(a.log_id.cmp(&b.log_id))
        });
        let bosses: Vec<BossHpRecord> = boss_npcs
            .into_iter()
            .map(|n| BossHpRecord {
                name: resolve(n.name).to_string(),
                npc_id: n.class_id,
                lowest_pct: n.lowest_hp_pct,
                lowest_at_secs: n.lowest_hp_at_secs,
                last_pct: n.hp_percent(),
                dead: n.is_dead || n.current_hp <= 0,
            })
            .collect();
        // Without those entered in the grace window
        let exit_secs = encounter
            .lifecycle
            .exit_combat_time
            .map(|t| encounter.lifecycle.combat_secs_at(t));
        let phases_seen: Vec<(String, f32)> = encounter
            .mechanics
            .phases_seen
            .iter()
            .filter(|(_, secs)| exit_secs.is_none_or(|exit| *secs <= exit))
            .cloned()
            .collect();
        // Furthest phase by definition order (phases can regress on a reset)
        let phase_reached = phases_seen
            .iter()
            .filter_map(|(id, _)| def.phases.iter().position(|p| &p.id == id))
            .max()
            .map(|i| PhaseRef {
                id: def.phases[i].id.clone(),
                name: def.phases[i].name.clone(),
                index: i as u16,
            });
        PullProgress {
            bosses,
            phase_reached,
            phases_seen,
        }
    });
    let deaths: Vec<PullDeath> = super::roster::pull_deaths(encounter)
        .map(|&(entity_id, secs, killer)| PullDeath {
            entity_id,
            name: encounter
                .roster
                .players
                .get(&entity_id)
                .map(|p| resolve(p.name).to_string())
                .unwrap_or_default(),
            secs,
            killer,
        })
        .collect();
    let success = super::lifecycle::determine_success(encounter);
    let partial = encounter.lifecycle.exit_combat_time.is_none();
    // A boss back at full HP after being damaged is a reset even without the single-instance detection firing
    let hp_reset = progress
        .as_ref()
        .is_some_and(|p| !p.bosses.is_empty() && p.bosses.iter().all(|b| b.last_pct >= 99.9 && b.lowest_pct < 99.0));
    // Wipe wins over reset: the boss resets to full HP after a wipe, and that last sample must not relabel the pull
    let end_reason = if success {
        PullEnd::Kill
    } else if encounter.roster.all_players_dead || encounter.lifecycle.ended_as_wipe() {
        PullEnd::Wipe
    } else if encounter.lifecycle.ended == Some(EndReason::Reset) || hp_reset {
        PullEnd::Reset
    } else if partial {
        PullEnd::LogEnd
    } else {
        match encounter.lifecycle.ended {
            Some(EndReason::LogEnd) => PullEnd::LogEnd,
            Some(EndReason::Pvp { .. }) => PullEnd::Loss,
            Some(EndReason::Exit | EndReason::Timeout) => PullEnd::LeftCombat,
            _ => PullEnd::Unknown,
        }
    };

    Some(EncounterSummary {
        encounter_id: encounter.id,
        display_name,
        encounter_type,
        start_time: encounter
            .lifecycle
            .enter_combat_time
            .map(|t| t.format("%Y-%m-%dT%H:%M:%S").to_string()),
        end_time: encounter
            .lifecycle
            .effective_end_time()
            .map(|t| t.format("%Y-%m-%dT%H:%M:%S").to_string()),
        duration_seconds,
        duration_ms: encounter.lifecycle.duration_ms(end_time).unwrap_or(0),
        success,
        // No team wipe = unknown
        pvp_outcome: (pvp_area_kind(area_id_for_classification) == Some(PvpAreaKind::Arena))
            .then(|| encounter.pvp.arena_outcome.unwrap_or(PvpOutcome::Unknown)),
        is_warzone: pvp_area_kind(area_id_for_classification) == Some(PvpAreaKind::Warzone),
        pvp_match_end: encounter.pvp.match_end,
        pvp_score: encounter.is_pvp().then(|| encounter.pvp.score.counters()),
        incoming_damage,
        area_name: encounter_area_name,
        area_id: area_id_for_classification,
        server: area.server.clone(),
        difficulty,
        difficulty_id: Some(difficulty_id_for_classification).filter(|id| *id != 0),
        boss_name,
        boss_id: encounter.active_boss_definition().map(|def| def.id.clone()),
        counters: encounter
            .mechanics
            .counters
            .iter()
            .map(|(id, value)| (id.clone(), *value))
            .collect(),
        raid_size: player_metrics.len() as u8,
        unexplained_deaths_are_stuck: encounter
            .active_boss_definition()
            .is_some_and(|d| d.unexplained_deaths_are_stuck),
        player_metrics,
        is_phase_start,
        instance_entered: instance_entered.map(str::to_string),
        npc_names,
        challenges,
        area_entered_line,
        event_start_line: encounter.metrics.first_event_line,
        event_end_line: encounter.metrics.last_event_line,
        parsely_link: None,
        parsely_rating,
        dummy_hp: encounter.roster.training_dummies().map(|npc| npc.max_hp as i64).max(),
        progress,
        deaths,
        end_reason,
        partial,
    })
}
