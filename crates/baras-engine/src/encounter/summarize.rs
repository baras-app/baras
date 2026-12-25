use baras_types::history::{BossHpRecord, PhaseRef, PullEnd, PullProgress};
use hashbrown::{HashMap, HashSet};

use super::history::{EncounterHistory, PullCounts};
use super::lifecycle::EndReason;
use super::metrics::PlayerMetrics;
use super::roster::PlayerInfo;
use super::summary::{ChallengeSummary, FinishedFight, challenge_summary};
use super::{CombatEncounter, PhaseType, PvpOutcome};
use crate::game_data::{BossInfo, ContentType, Difficulty, PvpAreaKind, is_pvp_area, lookup_boss, pvp_area_kind};
use crate::game_time::GameTime;
use crate::intern::resolve;
use crate::log::EntityType;
use crate::session::AreaInfo;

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
                    .get(&m.numbers.entity_id)
                    .is_some_and(|p| combat_start.is_none_or(|start| p.last_seen_at.is_some_and(|seen| seen >= start)))
            })
            .map(|m| m.numbers)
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
            Some(challenge_summary(encounter, def, val, None))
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
                dead: n.is_down(),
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
