use chrono::NaiveDateTime;
use hashbrown::HashMap;

use crate::dsl::HpMarker;
use crate::encounter::CombatEncounter;
use crate::game_time::GameTime;

use super::PlayerInfo;
use super::npc_state::{NpcState, boss_states};

#[derive(Debug, Clone, PartialEq)]
pub struct ActiveShield {
    pub label: String,
    pub remaining: i64,
    pub total: i64,
    /// See `ShieldDefinition::icon_id`
    pub icon_ability_id: Option<u64>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct OverlayHealthEntry {
    /// NPC `log_id`: disambiguates same-named entities
    pub entity_id: i64,
    pub name: String,
    pub target_name: Option<String>,
    /// From their discipline, when known
    #[serde(skip)]
    pub target_role: Option<crate::game_data::Role>,
    pub current: i32,
    pub max: i32,
    /// Encounter order, for sorting
    #[serde(skip)]
    pub first_seen_at: Option<NaiveDateTime>,
    #[serde(skip)]
    pub hp_markers: Vec<HpMarker>,
    #[serde(skip)]
    pub active_shields: Vec<ActiveShield>,
    /// HP% at which this entity is "pushed" out of combat
    #[serde(skip)]
    pub pushes_at: Option<f32>,
}

impl OverlayHealthEntry {
    pub fn percent(&self) -> f32 {
        if self.max > 0 {
            (self.current as f32 / self.max as f32) * 100.0
        } else {
            0.0
        }
    }

    pub fn is_pushed(&self) -> bool {
        self.pushes_at.is_some_and(|threshold| self.percent() <= threshold)
    }
}

/// `disciplines` is the session registry (source of truth for roles); the encounter's player records are the
/// fallback.
pub(crate) fn boss_health(enc: &CombatEncounter, disciplines: &HashMap<i64, PlayerInfo>) -> Vec<OverlayHealthEntry> {
    boss_states(enc, disciplines)
        .into_iter()
        .map(OverlayHealthEntry::from)
        .collect()
}

impl From<NpcState<'_>> for OverlayHealthEntry {
    fn from(npc: NpcState) -> Self {
        Self {
            entity_id: npc.entity_id,
            name: npc.name.to_string(),
            target_name: npc
                .target
                .filter(|target| target.is_player)
                .and_then(|target| target.name)
                .map(str::to_string),
            target_role: npc.target.and_then(|target| target.discipline).map(|d| d.role()),
            current: npc.hp,
            max: npc.max_hp,
            first_seen_at: npc.first_seen_at.map(GameTime::naive),
            hp_markers: npc.hp_markers.into_iter().cloned().collect(),
            active_shields: npc.shields,
            pushes_at: npc.pushes_at,
        }
    }
}
