//! Unified combat data for metric overlays

use std::collections::HashMap;
use std::sync::Arc;

use super::player_icons::{PlayerIcons, icons_by_id};
use crate::state::SharedState;
use baras_core::context::{ParsingSession, resolve};
use baras_core::encounter::summary::{ChallengePlayerSummary, classify_encounter, open_world_name};
use baras_core::encounter::{EncounterState, PhaseType, PvpScore};
use baras_core::game_data::{BossInfo, Difficulty, Discipline};
use baras_core::{CombatEncounter, EncounterSummary, EntityType, IncomingDamageRow, PlayerMetrics, SessionCache};
use baras_overlay::{ChallengeData, ChallengeEntry, Color, PersonalStats, PlayerContribution, PvpScorecardData};

/// An enemy absent from the log this long is dimmed with a counter.
const ENEMY_STALE_SECS: i64 = 20;

/// Calculate unified combat data for all overlays
pub(super) async fn calculate_combat_data(shared: &Arc<SharedState>) -> Option<CombatData> {
    let session_guard = shared.session.read().await;
    let session = session_guard.as_ref()?;
    let session = session.read().await;
    let cache = session.session_cache.as_ref()?;

    // Spec shows the discipline alone; class is the fallback before it's known
    let class_discipline = [&cache.player.discipline_name, &cache.player.class_name]
        .into_iter()
        .find(|s| !s.is_empty())
        .cloned();

    // Live encounter first, the last summary for initial hydration
    if let Some(encounter) = cache.last_combat_encounter() {
        live_data(&session, cache, encounter, class_discipline)
    } else {
        let summary = cache.encounter_history.summaries().last()?;
        Some(summary_data(cache, summary, class_discipline))
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Live encounter
// ═══════════════════════════════════════════════════════════════════════════

/// Full data from the encounter in progress (or its grace window), with challenges and phase
fn live_data(
    session: &ParsingSession,
    cache: &SessionCache,
    encounter: &CombatEncounter,
    class_discipline: Option<String>,
) -> Option<CombatData> {
    let player_entity_id = cache.player.id;
    let now = session.interpolated_game_time();
    let encounter_count = cache
        .encounters()
        .filter(|e| e.lifecycle.state != EncounterState::NotStarted)
        .map(|e| e.id + 1)
        .max()
        .unwrap_or(0) as usize;
    let encounter_time_secs = encounter.lifecycle.duration_seconds(now).unwrap_or(0) as u64;

    // Classify with the encounter's own area/difficulty (falls back to the cache)
    let area_id = encounter.ident.area_id.unwrap_or(cache.current_area.area_id);
    let difficulty_id = encounter
        .ident
        .difficulty_id
        .unwrap_or(cache.current_area.difficulty_id);
    let (encounter_type, boss_info) = classify_encounter(encounter, area_id, difficulty_id);
    let encounter_name = live_encounter_name(cache, encounter, encounter_type, boss_info, area_id);

    // Short "Master 8" label from the difficulty id; the localized area
    // name is the fallback for ids we don't know (blank in open world)
    let difficulty = short_difficulty(difficulty_id, &cache.current_area.difficulty_name);

    // Calculate metrics for all players (use session-level discipline registry)
    let entity_metrics =
        baras_core::encounter::metrics::calculate_entity_metrics(encounter, &cache.player_disciplines, now)?;
    let is_pvp = encounter.is_pvp();
    let metrics: Vec<PlayerMetrics> = entity_metrics
        .into_iter()
        .filter(|m| m.entity_type != EntityType::Npc)
        .map(|m| {
            let mut pm = m.to_player_metrics();
            // Faction relative to the local player (drives the friendly/enemy
            // split in metric overlays)
            if is_pvp {
                pm.pvp_faction = encounter.pvp.factions.faction_of(pm.entity_id, player_entity_id);
            }
            pm
        })
        .collect();

    // Only while still inside the PvP area — after zoning out the match is
    // over, and a re-shown overlay must not resurrect the ended match's
    // frames from the lingering encounter.
    let in_pvp_area = baras_core::game_data::is_pvp_area(cache.current_area.area_id);
    let enemy_frames = if is_pvp && in_pvp_area {
        enemy_frames(session, cache, encounter)
    } else {
        Vec::new()
    };

    // Per-source incoming damage for the local player (game-clock anchored
    // so the sliding window stays in sync with the display timer)
    let incoming_damage: Vec<IncomingDamageRow> = now
        .or(session.last_event_time)
        .map(|now| {
            encounter
                .metrics
                .incoming_damage
                .snapshot(now)
                .into_iter()
                .filter_map(|(id, rate, total)| {
                    let name = encounter.roster.get_entity_name(id)?;
                    Some(IncomingDamageRow {
                        entity_id: id,
                        name: resolve(name).to_string(),
                        rate,
                        total,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let challenges = encounter
        .challenges
        .is_active()
        .then(|| live_challenges(session, encounter, &metrics, player_entity_id));

    // Get phase info from encounter's boss state
    // Look up the phase display name from the boss definition
    let current_phase = encounter.mechanics.current_phase.as_ref().and_then(|phase_id| {
        encounter
            .active_boss_definition()
            .and_then(|def| def.phases.iter().find(|p| &p.id == phase_id).map(|p| p.name.clone()))
    });
    let phase_time_secs = encounter
        .mechanics
        .phase_started_at
        .zip(now.or(session.last_event_time))
        .map(|(start, now)| (now - start).num_milliseconds() as f32 / 1000.0)
        .unwrap_or(0.0);

    // The live round's medal count is the session's running value; a
    // finished one keeps the count frozen at its end
    let pvp_scorecard = encounter
        .is_pvp()
        .then(|| {
            let medals = if encounter.lifecycle.state == EncounterState::InCombat {
                cache.pvp_medals
            } else {
                encounter.pvp.score.medals
            };
            pvp_scorecard(
                &metrics,
                player_entity_id,
                &encounter.pvp.score,
                medals,
                area_id,
                encounter.ident.area_name.as_deref().unwrap_or_default(),
            )
        })
        .flatten();

    Some(CombatData {
        metrics,
        player_entity_id,
        encounter_time_secs,
        encounter_count,
        class_discipline,
        encounter_name,
        difficulty,
        challenges,
        current_phase,
        phase_time_secs,
        incoming_damage,
        is_warzone: encounter.is_warzone(),
        enemy_frames,
        pvp_scorecard,
    })
}

/// Encounter name with pull count.
/// Priority: definition name > hardcoded boss name > phase type
fn live_encounter_name(
    cache: &SessionCache,
    encounter: &CombatEncounter,
    encounter_type: PhaseType,
    boss_info: Option<&BossInfo>,
    area_id: i64,
) -> Option<String> {
    // PostCombat state alone doesn't mean the encounter is finalized.
    // During the grace period the encounter is PostCombat but still current, and
    // it is only added to history once push_new_encounter() replaces it.
    let is_finalized = encounter.id != cache.current_encounter().id;

    if is_finalized {
        // Encounter finalized and in history - use the display_name from history
        cache
            .encounter_history
            .summaries()
            .last()
            .map(|s| s.display_name.clone())
    } else if let Some(def) = encounter.active_boss_definition() {
        let pull_count = cache.encounter_history.peek_pull_count(&def.name);
        Some(format!("{} - {}", def.name, pull_count))
    } else if let Some(boss) = boss_info {
        // Hardcoded boss detected (no definition)
        let pull_count = cache.encounter_history.peek_pull_count(boss.boss);
        Some(format!("{} - {}", boss.boss, pull_count))
    } else {
        // Trash encounter - use phase type with trash count
        let trash_count = cache.encounter_history.peek_trash_count();
        match encounter_type {
            PhaseType::Raid => Some(format!("Raid Trash {trash_count}")),
            PhaseType::Flashpoint => Some(format!("Flashpoint Trash {trash_count}")),
            PhaseType::DummyParse => Some(format!("Dummy Parse {trash_count}")),
            PhaseType::PvP => Some(format!(
                "{} - {}",
                baras_core::game_data::pvp_match_label(area_id),
                trash_count
            )),
            PhaseType::OpenWorld => Some(open_world_name(
                encounter
                    .ident
                    .area_name
                    .as_deref()
                    .unwrap_or(&cache.current_area.area_name),
                trash_count,
            )),
        }
    }
}

/// Enemy player frames for the PvP enemy HP overlay: stable first-seen
/// slot order; discipline from the session registry (source of truth).
fn enemy_frames(
    session: &ParsingSession,
    cache: &SessionCache,
    encounter: &CombatEncounter,
) -> Vec<baras_overlay::EnemyFrame> {
    let player_entity_id = cache.player.id;
    let mut enemies: Vec<_> = encounter
        .roster
        .players
        .values()
        .filter(|p| {
            encounter.pvp.factions.faction_of(p.id, player_entity_id) == Some(baras_core::encounter::PvpFaction::Enemy)
        })
        .collect();
    // The grid holds one team; anyone beyond that was replaced mid-match
    // and the enemies we have not seen for longest are the ones who left.
    let team_size = match encounter.pvp_kind() {
        Some(baras_core::game_data::PvpAreaKind::Arena) => 4,
        _ => 8,
    };
    if enemies.len() > team_size {
        enemies.sort_by_key(|p| std::cmp::Reverse((p.last_seen_at, p.id)));
        enemies.truncate(team_size);
    }
    enemies.sort_by_key(|p| (p.first_seen_at, p.id));
    let now = session.interpolated_game_time().or(session.last_event_time);
    let stale_secs = |seen: Option<chrono::NaiveDateTime>| {
        let gone = (now? - seen?).num_seconds();
        (gone >= ENEMY_STALE_SECS).then_some(gone as u32)
    };
    enemies
        .into_iter()
        .map(|p| {
            let disc = cache
                .player_disciplines
                .get(&p.id)
                .and_then(|info| Discipline::from_guid(info.discipline_id));
            let target_id = if p.current_target_id != 0 {
                p.current_target_id
            } else {
                p.last_offensive_target_id
            };
            let target_name = (target_id != 0)
                .then(|| encounter.roster.get_entity_name(target_id))
                .flatten()
                .map(|n| resolve(n).to_string());
            baras_overlay::EnemyFrame {
                entity_id: p.id,
                name: resolve(p.name).to_string(),
                class_name: disc.map(|d| format!("{:?}", d.class())),
                discipline_icon: disc.map(|d| d.icon_name().to_string()),
                current_hp: p.current_hp as i64,
                max_hp: p.max_hp as i64,
                target_name,
                targeting_you: target_id == player_entity_id,
                // Last observed HP only: no revive tracking in PvP, a
                // respawn simply shows up alive in the next event.
                is_dead: p.current_hp == 0 && p.max_hp > 0,
                guarded: false,
                stale_secs: stale_secs(p.last_seen_at),
            }
        })
        .collect()
}

/// Challenge data from the encounter's tracker (persists with encounter, not boss state)
fn live_challenges(
    session: &ParsingSession,
    encounter: &CombatEncounter,
    metrics: &[PlayerMetrics],
    player_entity_id: i64,
) -> ChallengeData {
    let boss_name = encounter
        .active_boss_idx()
        .and_then(|idx| encounter.boss_definitions().get(idx).map(|def| def.name.clone()));
    let overall_duration = encounter.lifecycle.combat_time_secs.max(1.0);
    // Use exit time when in PostCombat (grace window) so duration doesn't keep ticking.
    // Fall back to last event time (game time) instead of system clock to avoid
    // clock skew between SWTOR's timestamps and the system clock.
    let current_time = encounter
        .lifecycle
        .exit_combat_time
        .or(session.last_event_time)
        .unwrap_or_else(|| chrono::Local::now().naive_local());

    let players = Contributions::new(metrics, player_entity_id);
    let player_lines = |by_player: &HashMap<i64, i64>, total: i64, duration: f32| {
        let mut lines: Vec<PlayerContribution> = by_player
            .iter()
            .map(|(&entity_id, &value)| {
                let name = encounter
                    .roster
                    .players
                    .get(&entity_id)
                    .map(|p| resolve(p.name).to_string())
                    .unwrap_or_else(|| format!("Player {}", entity_id));
                let percent = if total > 0 {
                    value as f32 / total as f32 * 100.0
                } else {
                    0.0
                };
                let per_second = (value > 0).then(|| value as f32 / duration);
                players.line(entity_id, name, value, percent, per_second)
            })
            .collect();
        lines.sort_by_key(|x| std::cmp::Reverse(x.value));
        lines
    };

    let entries = encounter
        .challenges
        .snapshot_live(current_time)
        .into_iter()
        .flat_map(|val| {
            // Use the challenge's own duration (phase-scoped or total)
            let challenge_duration = val.duration_secs.max(1.0);
            let total = ChallengeEntry {
                name: val.name.clone(),
                value: val.value,
                event_count: val.event_count,
                per_second: (val.value > 0).then(|| val.value as f32 / challenge_duration),
                by_player: player_lines(&val.by_player, val.value, challenge_duration),
                duration_secs: challenge_duration,
                enabled: val.enabled,
                color: val.color.map(rgba),
                columns: val.columns,
                is_occurrence: false,
            };
            let latest = val.occurrences.last().map(|o| {
                let duration = o.duration_secs(current_time).max(1.0);
                LatestWindow {
                    number: val.occurrences.len(),
                    value: o.value,
                    per_second: (o.value > 0).then(|| o.value as f32 / duration),
                    by_player: player_lines(&o.by_player, o.value, duration),
                    duration_secs: duration,
                }
            });
            with_latest(total, val.per_occurrence, latest)
        })
        .collect();

    ChallengeData {
        entries,
        boss_name,
        duration_secs: overall_duration,
        phase_durations: encounter.challenges.phase_durations().clone(),
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Summary fallback
// ═══════════════════════════════════════════════════════════════════════════

/// Data from the last finished encounter, for initial hydration when no live encounter exists
fn summary_data(cache: &SessionCache, summary: &EncounterSummary, class_discipline: Option<String>) -> CombatData {
    let player_entity_id = cache.player.id;
    let metrics = summary.player_metrics.clone();
    let pvp_scorecard = summary.pvp_score.as_ref().and_then(|s| {
        pvp_scorecard(
            &metrics,
            player_entity_id,
            s,
            s.medals,
            summary.area_id,
            &summary.area_name,
        )
    });
    let challenges = (!summary.challenges.is_empty()).then(|| summary_challenges(summary, player_entity_id));

    CombatData {
        player_entity_id,
        encounter_time_secs: summary.duration_seconds.max(0) as u64,
        encounter_count: cache.encounter_history.summaries().len(),
        class_discipline,
        encounter_name: Some(summary.display_name.clone()),
        difficulty: short_difficulty(
            cache.current_area.difficulty_id,
            summary.difficulty.as_deref().unwrap_or_default(),
        ),
        challenges,
        current_phase: None,
        phase_time_secs: 0.0,
        incoming_damage: summary.incoming_damage.clone(),
        is_warzone: summary.is_warzone,
        // Historical hydration: the match is over, enemy frames are stale
        enemy_frames: Vec::new(),
        pvp_scorecard,
        metrics,
    }
}

/// Challenge data from the summary's stored challenges
fn summary_challenges(summary: &EncounterSummary, player_entity_id: i64) -> ChallengeData {
    let players = Contributions::new(&summary.player_metrics, player_entity_id);
    let contributions = |lines: &[ChallengePlayerSummary]| -> Vec<PlayerContribution> {
        lines
            .iter()
            .map(|p| players.line(p.entity_id, p.name.clone(), p.value, p.percent, p.per_second))
            .collect()
    };
    let entries = summary
        .challenges
        .iter()
        .flat_map(|cs| {
            let total = ChallengeEntry {
                name: cs.name.clone(),
                value: cs.total_value,
                event_count: cs.event_count,
                per_second: cs.per_second,
                by_player: contributions(&cs.by_player),
                duration_secs: cs.duration_secs,
                enabled: true,
                color: cs.color.map(rgba),
                columns: cs.columns(),
                is_occurrence: false,
            };
            let latest = cs.occurrences.last().map(|o| LatestWindow {
                number: cs.occurrences.len(),
                value: o.total_value,
                per_second: o.per_second,
                by_player: contributions(&o.by_player),
                duration_secs: o.duration_secs,
            });
            with_latest(total, !cs.occurrences.is_empty(), latest)
        })
        .collect();
    ChallengeData {
        entries,
        boss_name: summary.boss_name.clone(),
        duration_secs: summary.duration_seconds.max(1) as f32,
        phase_durations: Default::default(),
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Challenge entries (live and summary)
// ═══════════════════════════════════════════════════════════════════════════

/// Challenge bar lines with the same icons and bold local player as the metric overlays
struct Contributions {
    icons: HashMap<i64, PlayerIcons>,
    local_id: i64,
}

impl Contributions {
    fn new(metrics: &[PlayerMetrics], local_id: i64) -> Self {
        Self {
            icons: icons_by_id(metrics),
            local_id,
        }
    }

    fn line(
        &self,
        entity_id: i64,
        name: String,
        value: i64,
        percent: f32,
        per_second: Option<f32>,
    ) -> PlayerContribution {
        let icons = self.icons.get(&entity_id);
        PlayerContribution {
            entity_id,
            name,
            value,
            percent,
            per_second,
            is_local: entity_id == self.local_id,
            class_icon: icons.and_then(|i| i.class_icon.clone()),
            discipline_icon: icons.and_then(PlayerIcons::discipline_icon),
            role: icons.and_then(PlayerIcons::role),
            class_name: icons.and_then(|i| i.class_name.clone()),
        }
    }
}

/// The latest window of a per-occurrence challenge
struct LatestWindow {
    number: usize,
    value: i64,
    per_second: Option<f32>,
    by_player: Vec<PlayerContribution>,
    duration_secs: f32,
}

/// The challenge's entry, renamed "(Total)" for a per-occurrence challenge,
/// followed by its latest window
fn with_latest(
    mut total: ChallengeEntry,
    per_occurrence: bool,
    latest: Option<LatestWindow>,
) -> impl Iterator<Item = ChallengeEntry> {
    let latest = latest.map(|w| ChallengeEntry {
        name: format!("{} (Individual #{})", total.name, w.number),
        value: w.value,
        event_count: 0,
        per_second: w.per_second,
        by_player: w.by_player,
        duration_secs: w.duration_secs,
        enabled: total.enabled,
        color: total.color,
        columns: total.columns,
        is_occurrence: true,
    });
    if per_occurrence {
        total.name = format!("{} (Total)", total.name);
    }
    std::iter::once(total).chain(latest)
}

fn rgba(c: [u8; 4]) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], c[3])
}

/// Scoreboard totals for the local player. Existing healing totals include
/// shields, which the scoreboard shows separately as protection.
fn pvp_scorecard(
    metrics: &[PlayerMetrics],
    player_id: i64,
    score: &PvpScore,
    medals: u32,
    area_id: i64,
    area_name: &str,
) -> Option<PvpScorecardData> {
    let me = metrics.iter().find(|m| m.entity_id == player_id)?;
    let kind = match baras_core::game_data::pvp_area_kind(area_id) {
        Some(baras_core::game_data::PvpAreaKind::Arena) => "Arena",
        _ => "Warzone",
    };
    Some(PvpScorecardData {
        title: format!("{kind} · {area_name}"),
        medals,
        damage: me.total_damage,
        healing: me.total_healing_effective - me.total_shielding,
        protection: me.total_shielding,
        damage_taken: me.total_damage_taken,
        killing_blows: score.killing_blows,
        participation_kills: score.participation_kills,
        deaths: score.deaths,
    })
}

/// Difficulty label for overlays: "Master 8" when the id is known, else the
/// raw game string, `None` when that's empty (open world).
fn short_difficulty(difficulty_id: i64, fallback: &str) -> Option<String> {
    Difficulty::from_difficulty_id(difficulty_id)
        .map(|d| d.short_label().to_string())
        .or_else(|| (!fallback.is_empty()).then(|| fallback.to_string()))
}

/// Unified combat data for metric overlays
#[derive(Debug, Clone)]
pub struct CombatData {
    /// Metrics for all players
    pub metrics: Vec<PlayerMetrics>,
    /// Entity ID of the primary player (for personal overlay)
    pub player_entity_id: i64,
    /// Duration of current encounter in seconds
    pub encounter_time_secs: u64,
    /// Number of encounters in the session
    pub encounter_count: usize,
    /// Player's discipline (e.g., "Corruption"), or class if discipline is unknown
    pub class_discipline: Option<String>,
    /// Current encounter display name (e.g., "Raid Trash 3" or "Dread Master Bestia Pull 1")
    pub encounter_name: Option<String>,
    /// Current area difficulty (e.g., "NiM 8") or phase type for non-instanced content
    pub difficulty: Option<String>,
    /// Challenge metrics for boss encounters (polled with other metrics)
    pub challenges: Option<ChallengeData>,
    /// Current boss phase (if in a defined encounter)
    pub current_phase: Option<String>,
    /// Time spent in the current phase (seconds)
    pub phase_time_secs: f32,
    /// Damage taken by the local player per source (Incoming Damage overlay)
    pub incoming_damage: Vec<IncomingDamageRow>,
    /// Warzone match in progress — metric overlays suppress the totals column
    pub is_warzone: bool,
    /// Enemy player frames (PvP enemy HP overlay); empty outside PvP
    pub enemy_frames: Vec<baras_overlay::EnemyFrame>,
    /// Local player's scorecard when the last fight was PvP
    pub pvp_scorecard: Option<PvpScorecardData>,
}

impl CombatData {
    /// Convert to PersonalStats by finding the player's entry in metrics
    pub fn to_personal_stats(&self) -> Option<PersonalStats> {
        let player = self.metrics.iter().find(|m| m.entity_id == self.player_entity_id)?;
        Some(PersonalStats {
            encounter_name: self.encounter_name.clone(),
            difficulty: self.difficulty.clone(),
            encounter_time_secs: self.encounter_time_secs,
            encounter_count: self.encounter_count,
            class_discipline: self.class_discipline.clone(),
            apm: player.apm,
            dps: player.dps as i32,
            edps: player.edps as i32,
            bossdps: player.bossdps as i32,
            total_damage: player.total_damage,
            total_damage_boss: player.total_damage_boss,
            hps: player.hps as i32,
            ehps: player.ehps as i32,
            total_healing: player.total_healing,
            total_healing_effective: player.total_healing_effective,
            dtps: player.dtps as i32,
            edtps: player.edtps as i32,
            total_damage_taken: player.total_damage_taken,
            total_damage_taken_effective: player.total_damage_taken_effective,
            ehtps: player.ehtps as i32,
            total_healing_received_effective: player.total_healing_received_effective,
            tps: player.tps as i32,
            total_threat: player.total_threat,
            damage_crit_pct: player.damage_crit_pct,
            heal_crit_pct: player.heal_crit_pct,
            effective_heal_pct: player.effective_heal_pct,
            defense_pct: player.defense_pct,
            shield_pct: player.shield_pct,
            total_shield_absorbed: player.total_shield_absorbed,
            current_phase: self.current_phase.clone(),
            phase_time_secs: self.phase_time_secs,
        })
    }
}
