use std::collections::BTreeMap;

use baras_types::{ChallengeColumns, Position};
use serde::{Deserialize, Serialize};

use super::challenge::players;
use super::player::role_name;
use super::{ChallengePlayer, ChallengeReport, DeathReport, FightKind, LogArea, PhaseReport, PlayerReport, Team};
use baras_engine::encounter::metrics::IncomingDamageRow;
use baras_engine::encounter::summary::ChallengeSummary;
use baras_engine::encounter::{self, ActiveShield, NpcState, PlayerState, PvpOutcome, Target};
use baras_engine::game_data::PvpAreaKind;
use baras_engine::{FightView, GameTime, PvpView};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveFight {
    pub encounter_id: u64,
    /// As it will be in summary.json
    pub name: String,
    pub kind: FightKind,
    /// Of the fight
    pub area: Option<LogArea>,
    pub elapsed_secs: f32,
    /// False in the seconds after combat, in which the fight can still go on
    pub in_combat: bool,
    pub boss_id: Option<String>,
    pub boss_name: Option<String>,
    pub phase: Option<String>,
    pub phase_name: Option<String>,
    /// Since the phase began
    pub phase_secs: Option<f32>,
    /// In the order entered
    pub phases: Vec<PhaseReport>,
    pub counters: BTreeMap<String, u32>,
    /// Of `npcs`, those on the BARAS app's boss health overlay
    pub bosses: Vec<LiveBoss>,
    /// Everybody seen, in the order they showed up
    pub npcs: Vec<LiveNpc>,
    /// Totals so far
    pub players: Vec<PlayerReport>,
    /// Health and targets, in the order they showed up
    pub player_states: Vec<LivePlayerState>,
    pub deaths: Vec<DeathReport>,
    /// Who hurts the player who logs, worst first
    pub incoming_damage: Vec<LiveIncomingDamage>,
    pub challenges: Vec<LiveChallenge>,
    pub pvp: Option<LivePvp>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveBoss {
    pub entity_id: i64,
    pub npc_id: i64,
    pub name: String,
    pub hp: i32,
    pub max_hp: i32,
    pub shields: Vec<LiveShield>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveShield {
    pub name: String,
    pub remaining: i64,
    pub total: i64,
    pub icon_ability_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveHpMarker {
    pub hp_pct: f32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveTarget {
    pub id: i64,
    /// None for somebody the fight has not shown yet
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveNpc {
    pub entity_id: i64,
    /// The same for all of its kind
    pub npc_id: i64,
    pub name: String,
    /// Of a player
    pub is_companion: bool,
    pub hp: i32,
    pub max_hp: i32,
    pub dead: bool,
    /// 0-100
    pub lowest_hp_pct: f32,
    pub target: Option<LiveTarget>,
    pub position: Option<Position>,
    /// Seconds into the fight, as all three
    pub first_seen_secs: Option<f32>,
    pub last_seen_secs: Option<f32>,
    pub died_at_secs: Option<f32>,
    pub is_boss: bool,
    pub is_kill_target: bool,
    pub show_on_hp_overlay: bool,
    /// HP% at which it leaves the fight without dying
    pub pushes_at: Option<f32>,
    pub hp_markers: Vec<LiveHpMarker>,
    pub shields: Vec<LiveShield>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LivePlayerState {
    pub id: i64,
    pub name: String,
    pub discipline: Option<String>,
    pub class: Option<String>,
    /// `tank`, `healer` or `dps`
    pub role: Option<String>,
    pub team: Option<Team>,
    pub hp: i32,
    pub max_hp: i32,
    pub dead: bool,
    pub target: Option<LiveTarget>,
    pub position: Option<Position>,
    pub first_seen_secs: Option<f32>,
    pub last_seen_secs: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveIncomingDamage {
    pub entity_id: i64,
    pub name: String,
    /// Over the last 20 seconds
    pub per_second: i64,
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveChallenge {
    #[serde(flatten)]
    pub report: ChallengeReport,
    /// Whether the definition wants it shown
    pub enabled: bool,
    /// RGBA
    pub color: Option<[u8; 4]>,
    /// What to show of each player
    pub columns: ChallengeColumns,
    /// Each time it was on, for a challenge that is counted per occurrence. The last can be going on
    pub windows: Vec<LiveChallengeWindow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveChallengeWindow {
    pub value: i64,
    pub duration_secs: f32,
    pub per_second: Option<f32>,
    pub players: Vec<ChallengePlayer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PvpKind {
    Warzone,
    Arena,
}

/// Counts are those of the player who logs
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LivePvp {
    pub kind: PvpKind,
    pub killing_blows: u32,
    pub participation_kills: u32,
    pub deaths: u32,
    /// In the whole match
    pub medals: u32,
    /// Of an arena round, once a whole team is dead
    pub won: Option<bool>,
    /// Ids in `player_states`, without enemies who were replaced
    pub enemies: Vec<i64>,
}

impl LiveFight {
    pub fn new(fight: &FightView) -> Self {
        let boss = fight.boss();
        let phase = fight.phase();
        let started_at = fight.started_at();
        let fight_secs = fight.duration_ms() as f32 / 1000.0;
        let npcs = fight.npcs();
        let mut players: Vec<_> = fight.players().iter().map(PlayerReport::from).collect();
        players.sort_unstable_by_key(|player| player.id);
        Self {
            encounter_id: fight.encounter_id(),
            name: fight.name(),
            kind: fight.kind().into(),
            area: Some(LogArea::from(&fight.area())).filter(|area| area.id != 0),
            elapsed_secs: fight.elapsed_secs(),
            in_combat: fight.is_in_combat(),
            boss_id: boss.map(|boss| boss.id.clone()),
            boss_name: boss.map(|boss| boss.name.clone()),
            phase: phase.map(str::to_owned),
            phase_name: fight.phase_name().map(str::to_owned),
            phase_secs: phase.map(|_| fight.phase_secs()),
            phases: fight
                .phases()
                .iter()
                .map(|phase| PhaseReport {
                    id: phase.id.to_owned(),
                    at_secs: phase.at_secs,
                })
                .collect(),
            counters: fight
                .counters()
                .into_iter()
                .map(|(id, value)| (id.to_owned(), value))
                .collect(),
            bosses: npcs
                .iter()
                .filter(|npc| npc.in_boss_health)
                .map(LiveBoss::from)
                .collect(),
            npcs: npcs.iter().map(|npc| LiveNpc::new(npc, started_at)).collect(),
            players,
            player_states: fight
                .player_states()
                .iter()
                .map(|player| LivePlayerState::new(player, started_at))
                .collect(),
            deaths: fight
                .deaths()
                .iter()
                .filter(|death| fight.victory_at().is_none() || death.secs <= fight_secs)
                .map(|death| DeathReport::new(death, fight_secs))
                .collect(),
            incoming_damage: fight.incoming_damage().into_iter().map(Into::into).collect(),
            challenges: fight.challenges().iter().map(LiveChallenge::from).collect(),
            pvp: fight.pvp().as_ref().map(LivePvp::from),
        }
    }
}

fn secs_into(started_at: Option<GameTime>, at: Option<GameTime>) -> Option<f32> {
    Some(at?.secs_since(started_at?))
}

impl From<&NpcState<'_>> for LiveBoss {
    fn from(npc: &NpcState) -> Self {
        Self {
            entity_id: npc.entity_id,
            npc_id: npc.npc_id,
            name: npc.name.to_owned(),
            hp: npc.hp,
            max_hp: npc.max_hp,
            shields: npc.shields.iter().map(LiveShield::from).collect(),
        }
    }
}

impl From<&ActiveShield> for LiveShield {
    fn from(shield: &ActiveShield) -> Self {
        Self {
            name: shield.label.clone(),
            remaining: shield.remaining,
            total: shield.total,
            icon_ability_id: shield.icon_ability_id,
        }
    }
}

impl From<Target<'_>> for LiveTarget {
    fn from(target: Target) -> Self {
        Self {
            id: target.id,
            name: target.name.map(str::to_owned),
        }
    }
}

impl LiveNpc {
    fn new(npc: &NpcState, started_at: Option<GameTime>) -> Self {
        Self {
            entity_id: npc.entity_id,
            npc_id: npc.npc_id,
            name: npc.name.to_owned(),
            is_companion: npc.is_companion,
            hp: npc.hp,
            max_hp: npc.max_hp,
            dead: npc.is_dead,
            lowest_hp_pct: npc.lowest_hp_pct,
            target: npc.target.map(LiveTarget::from),
            position: npc.position,
            first_seen_secs: secs_into(started_at, npc.first_seen_at),
            last_seen_secs: secs_into(started_at, npc.last_seen_at),
            died_at_secs: secs_into(started_at, npc.died_at),
            is_boss: npc.is_boss,
            is_kill_target: npc.is_kill_target,
            show_on_hp_overlay: npc.show_on_hp_overlay,
            pushes_at: npc.pushes_at,
            hp_markers: npc
                .hp_markers
                .iter()
                .map(|marker| LiveHpMarker {
                    hp_pct: marker.hp_percent,
                    name: marker.label.clone(),
                })
                .collect(),
            shields: npc.shields.iter().map(LiveShield::from).collect(),
        }
    }
}

impl LivePlayerState {
    fn new(player: &PlayerState, started_at: Option<GameTime>) -> Self {
        Self {
            id: player.id,
            name: player.name.to_owned(),
            discipline: player.discipline.map(|d| d.name().to_string()),
            class: player.discipline.map(|d| d.class().name().to_string()),
            role: player.discipline.map(|d| role_name(d.role())),
            team: player.faction.map(Team::from),
            hp: player.hp,
            max_hp: player.max_hp,
            dead: player.is_dead,
            target: player.target.map(LiveTarget::from),
            position: player.position,
            first_seen_secs: secs_into(started_at, player.first_seen_at),
            last_seen_secs: secs_into(started_at, player.last_seen_at),
        }
    }
}

impl From<IncomingDamageRow> for LiveIncomingDamage {
    fn from(row: IncomingDamageRow) -> Self {
        Self {
            entity_id: row.entity_id,
            name: row.name,
            per_second: row.rate,
            total: row.total,
        }
    }
}

impl From<&encounter::LiveChallenge<'_>> for LiveChallenge {
    fn from(challenge: &encounter::LiveChallenge) -> Self {
        let so_far: &ChallengeSummary = &challenge.so_far;
        Self {
            report: so_far.into(),
            enabled: challenge.definition.enabled,
            color: so_far.color,
            columns: challenge.definition.columns,
            windows: so_far
                .occurrences
                .iter()
                .map(|window| LiveChallengeWindow {
                    value: window.total_value,
                    duration_secs: window.duration_secs,
                    per_second: window.per_second,
                    players: players(&window.by_player),
                })
                .collect(),
        }
    }
}

impl From<&PvpView<'_>> for LivePvp {
    fn from(pvp: &PvpView) -> Self {
        let score = pvp.score();
        Self {
            kind: match pvp.kind() {
                PvpAreaKind::Warzone => PvpKind::Warzone,
                PvpAreaKind::Arena => PvpKind::Arena,
            },
            killing_blows: score.killing_blows,
            participation_kills: score.participation_kills,
            deaths: score.deaths,
            medals: score.medals,
            won: match pvp.outcome() {
                Some(PvpOutcome::Win) => Some(true),
                Some(PvpOutcome::Loss) => Some(false),
                Some(PvpOutcome::Unknown) | None => None,
            },
            enemies: pvp.enemies().iter().map(|player| player.id).collect(),
        }
    }
}
