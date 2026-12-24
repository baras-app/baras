use std::collections::BTreeMap;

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
use crate::context::{ChallengeColumns, GameTime, resolve};
use crate::debug_log;
use crate::dsl::{ChallengeDefinition, ChallengeMetric};
use crate::game_data::{
    BossInfo, ContentType, Difficulty, PvpAreaKind, is_pvp_area, lookup_boss, pvp_area_kind, pvp_match_label,
};
use crate::state::info::AreaInfo;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChallengeSummary {
    /// Of its definition
    pub id: String,
    pub name: String,
    pub metric: ChallengeMetric,
    pub total_value: i64,
    pub event_count: u32,
    pub duration_secs: f32,
    pub per_second: Option<f32>,
    pub by_player: Vec<ChallengePlayerSummary>,
    pub columns: ChallengeColumns,
    /// None = use overlay default
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 4]>,
    /// Per-occurrence challenges only
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrences: Vec<ChallengeOccurrenceSummary>,
    pub personal_best: bool,
}

impl ChallengeSummary {
    /// A window still open is cut off at `now`
    pub(super) fn of(
        encounter: &CombatEncounter,
        def: &ChallengeDefinition,
        val: ChallengeValue,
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
        let duration_secs = val.duration_secs.max(1.0);
        Self {
            metric: def.metric,
            personal_best: def.personal_best,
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
            columns: val.columns,
            color: val.color,
            id: val.id,
            name: val.name,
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

/// A fight that is over: its numbers, and what identifies it
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FinishedFight {
    pub encounter_id: u64,
    /// e.g. "Brontes - 3"
    #[serde(rename = "display_name")]
    pub name: String,
    #[serde(rename = "encounter_type")]
    pub kind: PhaseType,
    /// Its JSON has whole seconds, as all times here
    #[serde(rename = "start_time", with = "iso_seconds")]
    pub started_at: GameTime,
    /// None when the log stops before the fight does
    #[serde(rename = "end_time", with = "iso_seconds::option")]
    pub ended_at: Option<GameTime>,
    pub duration_seconds: i64,
    /// Same span to the millisecond
    pub duration_ms: i64,
    pub success: bool,
    /// Inferred from faction deaths (None for non-arena encounters)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvp_outcome: Option<PvpOutcome>,
    /// 8-player warzone matches (metric overlays hide totals)
    pub is_warzone: bool,
    pub pvp_match_end: bool,
    /// PvP only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvp_score: Option<super::PvpScore>,
    /// Rate = encounter-wide DTPS here
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub incoming_damage: Vec<super::metrics::IncomingDamageRow>,
    pub area_name: String,
    /// 0 when unknown
    pub area_id: i64,
    /// e.g. `he3000`
    pub server: String,
    /// In the game's language, unlike the id
    #[serde(rename = "difficulty")]
    pub difficulty_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difficulty_id: Option<i64>,
    pub boss_name: Option<String>,
    /// Definition id; None without one (trash, world bosses)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_id: Option<String>,
    /// As the fight closed; one that never changed is absent
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, u32>,
    #[serde(rename = "player_metrics")]
    pub players: Vec<PlayerMetrics>,
    /// The first one in another area or instance than the fight before it
    #[serde(rename = "is_phase_start")]
    pub starts_section: bool,
    /// None in the open world. The section's time in the instance counts from it
    #[serde(with = "iso_seconds::option")]
    pub instance_entered: Option<GameTime>,
    pub npc_names: Vec<String>,

    // ─── Line numbers in the log ─────────────────────────────────────────────
    pub area_entered_line: Option<u64>,
    /// After the previous encounter ended
    pub event_start_line: Option<u64>,
    /// Includes grace period
    pub event_end_line: Option<u64>,

    // ─── Challenge Results ────────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub challenges: Vec<ChallengeSummary>,

    /// Dummy parses only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dummy_hp: Option<i64>,

    // ─── How far it got ──────────────────────────────────────────────────────
    /// None for PvP, dummies and unknown bosses
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<PullProgress>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deaths: Vec<PullDeath>,
    pub raid_size: u8,
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub unexplained_deaths_are_stuck: bool,
    pub end_reason: PullEnd,
    /// Combat never exited before the log ended (truncated / still writing)
    pub partial: bool,
}

mod iso_seconds {
    use chrono::NaiveDateTime;
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::context::GameTime;

    pub fn serialize<S: Serializer>(at: &GameTime, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&at.iso())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<GameTime, D::Error> {
        NaiveDateTime::deserialize(from).map(GameTime::from_log)
    }

    pub mod option {
        use serde::Serialize;

        use super::*;

        pub fn serialize<S: Serializer>(at: &Option<GameTime>, to: S) -> Result<S::Ok, S::Error> {
            at.map(GameTime::iso).serialize(to)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<GameTime>, D::Error> {
            Ok(Option::<NaiveDateTime>::deserialize(from)?.map(GameTime::from_log))
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct EncounterHistory {
    summaries: Vec<FinishedFight>,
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

    pub fn add(&mut self, summary: FinishedFight) {
        self.summaries.push(summary);
    }

    pub fn summaries(&self) -> &[FinishedFight] {
        &self.summaries
    }

    pub fn clear(&mut self) {
        self.summaries.clear();
        self.counts = PullCounts::default();
    }

    pub(crate) fn pull_counts(&self) -> &PullCounts {
        &self.counts
    }

    pub(crate) fn restored(summaries: Vec<FinishedFight>, counts: PullCounts) -> Self {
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

pub(crate) fn finished_fight(
    encounter: &CombatEncounter,
    area: &AreaInfo,
    history: &mut EncounterHistory,
    player_disciplines: &HashMap<i64, PlayerInfo>,
    local_player_id: i64,
    // The first encounter in a different server instance of its area (a reset), per the NPC ids of its visit
    new_instance: bool,
    instance_entered: Option<GameTime>,
) -> Option<FinishedFight> {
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
        "finished_fight: all_dead={}, players={}, states=[{}]",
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
    let starts_section = history
        .summaries()
        .last()
        .map(|last| {
            last.area_name != encounter_area_name
                || new_instance
                || (is_pvp_area(area_id_for_classification) && last.area_entered_line != area_entered_line)
        })
        .unwrap_or(true);

    if starts_section {
        history.counts = PullCounts::default();
    }

    let (kind, boss_info) = classify_encounter(encounter, area_id_for_classification, difficulty_id_for_classification);

    let boss_name = boss_name(encounter, boss_info).map(str::to_string);
    let name = history.next_name(
        kind,
        boss_name.as_deref(),
        area_id_for_classification,
        &encounter_area_name,
    );
    history.count(boss_name.as_deref());

    let combat_start = encounter.lifecycle.enter_combat_time;
    let players: Vec<PlayerMetrics> =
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

    let difficulty_name = encounter.ident.difficulty_name.clone().or_else(|| {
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
        .filter_map(|val| {
            let def = encounter.challenges.definitions().iter().find(|d| d.id == val.id)?;
            Some(ChallengeSummary::of(encounter, def, val, None))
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

    Some(FinishedFight {
        encounter_id: encounter.id,
        name,
        kind,
        started_at: GameTime::from_log(encounter.lifecycle.enter_combat_time?),
        ended_at: encounter.lifecycle.effective_end_time().map(GameTime::from_log),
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
        difficulty_name,
        difficulty_id: Some(difficulty_id_for_classification).filter(|id| *id != 0),
        boss_name,
        boss_id: encounter.active_boss_definition().map(|def| def.id.clone()),
        counters: encounter
            .mechanics
            .counters
            .iter()
            .map(|(id, value)| (id.clone(), *value))
            .collect(),
        raid_size: players.len() as u8,
        unexplained_deaths_are_stuck: encounter
            .active_boss_definition()
            .is_some_and(|d| d.unexplained_deaths_are_stuck),
        players,
        starts_section,
        instance_entered,
        npc_names,
        challenges,
        area_entered_line,
        event_start_line: encounter.metrics.first_event_line,
        event_end_line: encounter.metrics.last_event_line,
        dummy_hp: encounter.roster.training_dummies().map(|npc| npc.max_hp as i64).max(),
        progress,
        deaths: super::roster::death_list(encounter),
        end_reason,
        partial,
    })
}
