use std::collections::BTreeMap;

use baras_types::ChallengeColumns;
use baras_types::history::{BossHpRecord, PhaseRef, PullDeath, PullEnd, PullProgress};
use chrono::NaiveDateTime;
use hashbrown::{HashMap, HashSet};
use serde::{Deserialize, Serialize};

use super::CombatEncounter;
use super::PhaseType;
use super::PvpOutcome;
use super::challenges::ChallengeValue;
use super::challenges::occurrence_summary::{ChallengeOccurrenceSummary, player_summaries, rate};
use super::lifecycle::EndReason;
use super::metrics::PlayerMetrics;
use super::roster::PlayerInfo;
use crate::combat_log::EntityType;
use crate::context::resolve;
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
    /// A window still open is cut off at `now`
    pub(super) fn of(
        encounter: &CombatEncounter,
        val: ChallengeValue,
        difficulty_id: i64,
        now: Option<NaiveDateTime>,
    ) -> Self {
        let name_of = |entity_id: i64| {
            encounter
                .roster
                .players
                .get(&entity_id)
                .map(|p| resolve(p.name).to_string())
                .unwrap_or_else(|| format!("Player {}", entity_id))
        };
        // Parsely rates a challenge on the boss's top tier only: lower tiers keep it unrated
        let top_tier = encounter
            .active_boss_definition()
            .zip(Difficulty::from_difficulty_id(difficulty_id))
            .is_some_and(|(def, d)| d.is_top_tier_of(&def.difficulties));
        let def = encounter.challenges.definitions().iter().find(|d| d.id == val.id);
        let duration_secs = val.duration_secs.max(1.0);
        Self {
            metric: def
                .map(|d| format!("{:?}", d.metric))
                .unwrap_or_else(|| format!("{:?}", val.columns)),
            personal_best: def.is_none_or(|d| d.personal_best),
            parsely: def.and_then(|d| d.parsely.clone()).filter(|_| top_tier),
            total_value: val.value,
            event_count: val.event_count,
            duration_secs,
            per_second: rate(val.value, duration_secs),
            by_player: player_summaries(&val.by_player, val.value, duration_secs, name_of),
            occurrences: val
                .occurrences
                .iter()
                .map(|o| ChallengeOccurrenceSummary::new(o, now, name_of))
                .collect(),
            columns: format!("{:?}", val.columns),
            color: val.color,
            name: val.name,
        }
    }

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

#[derive(Debug, Clone, Default)]
pub struct EncounterHistory {
    summaries: Vec<EncounterSummary>,
    counts: PullCounts,
}

/// Of the instance being played, for the names
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct PullCounts {
    bosses: BTreeMap<String, u32>,
    trash: u32,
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
        self.counts = PullCounts::default();
    }

    pub(crate) fn pull_counts(&self) -> &PullCounts {
        &self.counts
    }

    pub(crate) fn restored(summaries: Vec<EncounterSummary>, counts: PullCounts) -> Self {
        Self { summaries, counts }
    }

    /// What the next fight of its kind is called: "Brontes - 3", "Raid Trash 4", "Tatooine - 3"
    pub(crate) fn next_name(
        &self,
        encounter_type: PhaseType,
        boss_name: Option<&str>,
        area_id: i64,
        area_name: &str,
    ) -> String {
        let before = match boss_name {
            Some(name) => self.counts.bosses.get(name).copied().unwrap_or(0),
            None => self.counts.trash,
        };
        let count = before + 1;
        match (encounter_type, boss_name) {
            (_, Some(name)) => format!("{name} - {count}"),
            (PhaseType::Raid, None) => format!("Raid Trash {count}"),
            (PhaseType::Flashpoint, None) => format!("Flashpoint Trash {count}"),
            (PhaseType::DummyParse, None) => format!("Dummy Parse {count}"),
            (PhaseType::PvP, None) => format!("{} - {count}", pvp_match_label(area_id)),
            (PhaseType::OpenWorld, None) if area_name.is_empty() => format!("Open World - {count}"),
            (PhaseType::OpenWorld, None) => format!("{area_name} - {count}"),
        }
    }

    fn count(&mut self, boss_name: Option<&str>) {
        match boss_name {
            Some(name) => *self.counts.bosses.entry(name.to_string()).or_insert(0) += 1,
            None => self.counts.trash += 1,
        }
    }
}

/// The active definition's name first, so that non-boss trigger entities name the fight too
pub(crate) fn boss_name<'a>(encounter: &'a CombatEncounter, boss_info: Option<&'static BossInfo>) -> Option<&'a str> {
    encounter
        .active_boss_definition()
        .map(|def| def.name.as_str())
        .or(boss_info.map(|info| info.boss))
}

/// In entry order with combat seconds, without those entered in the grace window
pub(crate) fn phases_seen(encounter: &CombatEncounter) -> impl Iterator<Item = &(String, f32)> {
    let lifecycle = &encounter.lifecycle;
    let exit_secs = lifecycle.exit_combat_time.map(|t| lifecycle.combat_secs_at(t));
    encounter
        .mechanics
        .phases_seen
        .iter()
        .filter(move |(_, secs)| exit_secs.is_none_or(|exit| *secs <= exit))
}

/// By difficulty ID, with training dummy override. The boss is a hardcoded one, only for a fight with a boss NPC
pub(crate) fn classify_encounter(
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
        history.counts = PullCounts::default();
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

    let boss_name = boss_name(encounter, boss_info).map(str::to_string);
    let display_name = history.next_name(
        encounter_type,
        boss_name.as_deref(),
        area_id_for_classification,
        &encounter_area_name,
    );
    history.count(boss_name.as_deref());

    let combat_start = encounter.lifecycle.enter_combat_time;
    let player_metrics: Vec<PlayerMetrics> =
        super::metrics::calculate_entity_metrics(encounter, player_disciplines, local_player_id, end_time)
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
            .map(|m| m.to_player_metrics())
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

    let challenges: Vec<ChallengeSummary> = encounter
        .challenges
        .snapshot()
        .into_iter()
        .filter(|val| val.event_count > 0)
        .map(|val| ChallengeSummary::of(encounter, val, difficulty_id_for_classification, None))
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
        let phases_seen: Vec<(String, f32)> = phases_seen(encounter).cloned().collect();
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
        deaths: super::roster::death_list(encounter),
        end_reason,
        partial,
    })
}
