use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::player_icons::{PlayerIcons, icons_by_id};
use super::{LiveSession, OverlayUpdate};
use crate::mailbox;
use crate::state::SharedState;
use baras_engine::dsl::LoadedBoss;
use baras_engine::fight::PvpScore;
use baras_engine::fight::metrics::{IncomingDamageRow, PlayerMetrics};
use baras_engine::fight::summary::{ChallengePlayerSummary, ChallengeSummary, FinishedFight};
use baras_engine::game_data::{Difficulty, PvpAreaKind, is_pvp_area, pvp_area_kind};
use baras_engine::log::EntityKind;
use baras_engine::{Engine, FightView, GameTime, PvpView};
use baras_overlay::{
    ChallengeData, ChallengeEntry, Color, EnemyFrame, PersonalStats, PlayerContribution, PvpScorecardData,
};

#[cfg(test)]
#[path = "combat_data_recording_tests.rs"]
mod recording_tests;
#[cfg(test)]
#[path = "combat_data_tests.rs"]
mod tests;

/// Dimmed with a counter after this long absent from the log.
const ENEMY_STALE_SECS: i64 = 20;

pub(super) async fn calculate_combat_data(shared: &Arc<SharedState>) -> Option<CombatData> {
    let session_guard = shared.session.read().await;
    let session = session_guard.as_ref()?;
    let session = session.read().await;
    shown_data(&session)
}

/// Sends while it holds the session, so data from before a pick can never arrive after it
pub(super) async fn send_combat_data(shared: &SharedState, overlay_tx: &mailbox::Sender<OverlayUpdate>) {
    shared
        .read_session(|session| {
            if let Some(data) = shown_data(session)
                && !data.metrics.is_empty()
            {
                overlay_tx.send(OverlayUpdate::DataUpdated(data));
            }
        })
        .await;
}

/// For the overlays. False when nothing changes: in combat, without such a finished fight, or with the setting off
pub(super) async fn pick_fight(shared: &SharedState, fight: Option<u64>) -> bool {
    let follows = async || shared.config.read().await.overlay_behavior.follow_data_explorer;
    if fight.is_some() && !follows().await {
        return false;
    }
    let Some(session) = shared.session.read().await.clone() else {
        return false;
    };
    let picked = session.write().await.pick_fight(fight);
    // Turned off since the first look: that has dropped the pick already, maybe just before this one
    if fight.is_some() && !follows().await {
        return session.write().await.pick_fight(None);
    }
    picked
}

/// The fight picked in the Data Explorer, else the newest
fn shown_data(session: &LiveSession) -> Option<CombatData> {
    match session.picked_fight() {
        Some(fight) => Some(CombatData {
            picked: true,
            ..summary_data(session, fight)
        }),
        None => combat_data(session),
    }
}

fn combat_data(engine: &Engine) -> Option<CombatData> {
    let player = engine.player();
    let player_entity_id = player.as_ref().map_or(0, |player| player.id);
    // Spec shows the discipline alone; class is the fallback before it's known
    let class_discipline = player
        .into_iter()
        .flat_map(|player| [player.discipline_name, player.class_name])
        .find(|s| !s.is_empty())
        .map(str::to_string);

    // Live encounter first, the last summary for initial hydration
    match engine.latest_fight() {
        Some(fight) => live_data(engine, &fight, player_entity_id, class_discipline),
        None => {
            let summary = engine.fights().last()?;
            Some(summary_data(engine, summary))
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Live encounter
// ═══════════════════════════════════════════════════════════════════════════

fn live_data(
    engine: &Engine,
    fight: &FightView,
    player_entity_id: i64,
    class_discipline: Option<String>,
) -> Option<CombatData> {
    let duration_ms = fight.duration_ms();
    if duration_ms <= 0 {
        return None;
    }
    let area = fight.area();
    let player_area = engine.area();
    let metrics: Vec<PlayerMetrics> = fight
        .metrics()
        .into_iter()
        .filter(|m| m.kind != EntityKind::Npc)
        .map(|m| m.numbers)
        .collect();
    let pvp = fight.pvp();

    // Only while still inside the PvP area: after zoning out, a re-shown overlay must not resurrect
    // the ended match's frames from the lingering encounter.
    let in_pvp_area = player_area.as_ref().is_some_and(|area| is_pvp_area(area.id));
    let enemy_frames = pvp
        .filter(|_| in_pvp_area)
        .map(|pvp| enemy_frames(engine, &pvp, player_entity_id))
        .unwrap_or_default();
    let pvp_scorecard = pvp.and_then(|pvp| pvp_scorecard(&metrics, player_entity_id, &pvp.score(), area.id, area.name));

    Some(CombatData {
        challenges: live_challenges(fight, &metrics, player_entity_id),
        metrics,
        player_entity_id,
        encounter_time_secs: (duration_ms / 1000) as u64,
        encounter_count: fight.fight_id() as usize + 1,
        class_discipline,
        encounter_name: Some(fight.name()),
        // The localized name is the fallback for unknown ids (blank in open world)
        difficulty: short_difficulty(
            area.difficulty_id.unwrap_or(0),
            player_area.map_or("", |area| area.difficulty_name),
        ),
        current_phase: fight.phase_name().map(str::to_string),
        phase_time_secs: fight.phase_secs(),
        incoming_damage: fight.incoming_damage(),
        is_warzone: pvp.is_some_and(|pvp| pvp.kind() == PvpAreaKind::Warzone),
        enemy_frames,
        pvp_scorecard,
        picked: false,
    })
}

fn enemy_frames(engine: &Engine, pvp: &PvpView, player_entity_id: i64) -> Vec<EnemyFrame> {
    let stale_secs = |seen: Option<GameTime>| {
        let gone = (engine.now()? - seen?).num_seconds();
        (gone >= ENEMY_STALE_SECS).then_some(gone as u32)
    };
    pvp.enemies()
        .into_iter()
        .map(|p| EnemyFrame {
            entity_id: p.id,
            name: p.name.to_string(),
            class_name: p.discipline.map(|d| format!("{:?}", d.class())),
            discipline_icon: p.discipline.map(|d| d.icon_name().to_string()),
            current_hp: p.hp as i64,
            max_hp: p.max_hp as i64,
            target_name: p.target.and_then(|target| target.name).map(str::to_string),
            targeting_you: p.target.is_some_and(|target| target.id == player_entity_id),
            is_dead: p.is_dead,
            guarded: false,
            stale_secs: stale_secs(p.last_seen_at),
        })
        .collect()
}

/// None for a fight without a boss
fn live_challenges(fight: &FightView, metrics: &[PlayerMetrics], player_entity_id: i64) -> Option<ChallengeData> {
    let boss = fight.boss();
    let challenges = fight.challenges();
    if boss.is_none() && challenges.is_empty() {
        return None;
    }
    let players = Contributions::new(metrics, player_entity_id);
    Some(ChallengeData {
        entries: challenges
            .iter()
            .flat_map(|c| players.entries(&c.so_far, c.definition.enabled, c.definition.per_occurrence))
            .collect(),
        boss_name: boss.map(|boss| boss.name.clone()),
        duration_secs: fight.combat_secs().max(1.0),
        phase_durations: fight
            .phase_totals()
            .into_iter()
            .map(|(id, secs)| (id.to_string(), secs))
            .collect(),
    })
}

// ═══════════════════════════════════════════════════════════════════════════
// Finished fight
// ═══════════════════════════════════════════════════════════════════════════

/// All of it as it was in that fight: the player may be elsewhere and play another discipline by now
fn summary_data(engine: &Engine, summary: &FinishedFight) -> CombatData {
    let player_entity_id = engine.player().map_or(0, |player| player.id);
    let metrics: Vec<PlayerMetrics> = summary.players.iter().chain(&summary.companions).cloned().collect();
    let class_discipline = metrics
        .iter()
        .find(|player| player.entity_id == player_entity_id)
        .into_iter()
        .flat_map(|player| [&player.discipline_name, &player.class_name])
        .flatten()
        .find(|name| !name.is_empty())
        .cloned();
    let pvp_scorecard = summary
        .pvp_score
        .as_ref()
        .and_then(|score| pvp_scorecard(&metrics, player_entity_id, score, summary.area_id, &summary.area_name));
    let challenges = (!summary.challenges.is_empty()).then(|| summary_challenges(engine, summary, player_entity_id));

    CombatData {
        player_entity_id,
        encounter_time_secs: summary.duration_seconds.max(0) as u64,
        encounter_count: summary.fight_id as usize + 1,
        class_discipline,
        encounter_name: Some(summary.name.clone()),
        difficulty: short_difficulty(
            summary.difficulty_id.unwrap_or(0),
            summary.difficulty_name.as_deref().unwrap_or_default(),
        ),
        challenges,
        current_phase: None,
        phase_time_secs: 0.0,
        incoming_damage: summary.incoming_damage.clone(),
        is_warzone: summary.is_warzone,
        // Historical hydration: the match is over, enemy frames are stale
        enemy_frames: Vec::new(),
        pvp_scorecard,
        picked: false,
        metrics,
    }
}

fn summary_challenges(engine: &Engine, summary: &FinishedFight, player_entity_id: i64) -> ChallengeData {
    let switched_off = switched_off_challenges(engine, summary);
    let players = Contributions::new(&summary.players, player_entity_id);
    ChallengeData {
        entries: summary
            .challenges
            .iter()
            .flat_map(|c| players.entries(c, !switched_off.contains(&c.id), !c.occurrences.is_empty()))
            .collect(),
        boss_name: summary.boss_name.clone(),
        duration_secs: summary.duration_seconds.max(1) as f32,
        phase_durations: Default::default(),
    }
}

/// A summary has every challenge, also those the user switched off
fn switched_off_challenges(engine: &Engine, summary: &FinishedFight) -> HashSet<String> {
    let ids = |bosses: &[LoadedBoss]| {
        bosses
            .iter()
            .filter(|boss| Some(&boss.id) == summary.boss_id.as_ref())
            .flat_map(|boss| &boss.challenges)
            .filter(|challenge| !challenge.enabled)
            .map(|challenge| challenge.id.clone())
            .collect()
    };
    match engine.area_bosses(summary.area_id) {
        Some(bosses) => ids(bosses),
        None => engine
            .load_area_definitions(summary.area_id)
            .map(|area| ids(&area.bosses))
            .unwrap_or_default(),
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Challenge entries (live and summary)
// ═══════════════════════════════════════════════════════════════════════════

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

    fn lines(&self, players: &[ChallengePlayerSummary]) -> Vec<PlayerContribution> {
        players
            .iter()
            .map(|p| {
                let icons = self.icons.get(&p.entity_id);
                PlayerContribution {
                    entity_id: p.entity_id,
                    name: p.name.clone(),
                    value: p.value,
                    percent: p.percent,
                    per_second: p.per_second,
                    is_local: p.entity_id == self.local_id,
                    class_icon: icons.and_then(|i| i.class_icon.clone()),
                    discipline_icon: icons.and_then(PlayerIcons::discipline_icon),
                    role: icons.and_then(PlayerIcons::role),
                    class_name: icons.and_then(|i| i.class_name.clone()),
                }
            })
            .collect()
    }

    /// The challenge, named "(Total)" when it is per occurrence, then its latest window
    fn entries(
        &self,
        challenge: &ChallengeSummary,
        enabled: bool,
        per_occurrence: bool,
    ) -> impl Iterator<Item = ChallengeEntry> + use<> {
        let c = challenge;
        let color = c.color.map(rgba);
        let columns = c.columns;
        let total = ChallengeEntry {
            name: match per_occurrence {
                true => format!("{} (Total)", c.name),
                false => c.name.clone(),
            },
            value: c.total_value,
            event_count: c.event_count,
            per_second: c.per_second,
            by_player: self.lines(&c.by_player),
            duration_secs: c.duration_secs,
            enabled,
            color,
            columns,
            is_occurrence: false,
        };
        let latest = c.occurrences.last().map(|o| ChallengeEntry {
            name: format!("{} (Individual #{})", c.name, c.occurrences.len()),
            value: o.total_value,
            event_count: 0,
            per_second: o.per_second,
            by_player: self.lines(&o.by_player),
            duration_secs: o.duration_secs,
            enabled,
            color,
            columns,
            is_occurrence: true,
        });
        std::iter::once(total).chain(latest)
    }
}

fn rgba(c: [u8; 4]) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], c[3])
}

/// Healing totals include shields, which the scoreboard shows separately as protection.
fn pvp_scorecard(
    metrics: &[PlayerMetrics],
    player_id: i64,
    score: &PvpScore,
    area_id: i64,
    area_name: &str,
) -> Option<PvpScorecardData> {
    let me = metrics.iter().find(|m| m.entity_id == player_id)?;
    let kind = match pvp_area_kind(area_id) {
        Some(PvpAreaKind::Arena) => "Arena",
        _ => "Warzone",
    };
    Some(PvpScorecardData {
        title: format!("{kind} · {area_name}"),
        medals: score.medals,
        damage: me.total_damage,
        healing: me.total_healing_effective - me.total_shielding,
        protection: me.total_shielding,
        damage_taken: me.total_damage_taken,
        killing_blows: score.killing_blows,
        participation_kills: score.participation_kills,
        deaths: score.deaths,
    })
}

/// `None` when the raw game string is empty (open world).
fn short_difficulty(difficulty_id: i64, fallback: &str) -> Option<String> {
    Difficulty::from_difficulty_id(difficulty_id)
        .map(|d| d.short_label())
        .or_else(|| (!fallback.is_empty()).then(|| fallback.to_string()))
}

#[derive(Debug, Clone)]
pub struct CombatData {
    pub metrics: Vec<PlayerMetrics>,
    pub player_entity_id: i64,
    pub encounter_time_secs: u64,
    pub encounter_count: usize,
    /// Class if discipline is unknown
    pub class_discipline: Option<String>,
    pub encounter_name: Option<String>,
    pub difficulty: Option<String>,
    pub challenges: Option<ChallengeData>,
    pub current_phase: Option<String>,
    pub phase_time_secs: f32,
    pub incoming_damage: Vec<IncomingDamageRow>,
    pub is_warzone: bool,
    pub enemy_frames: Vec<EnemyFrame>,
    pub pvp_scorecard: Option<PvpScorecardData>,
    /// In the Data Explorer, so what only shows live fights leaves it alone
    pub picked: bool,
}

impl CombatData {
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
