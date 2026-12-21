use chrono::NaiveDateTime;
use hashbrown::{HashMap, HashSet};

use crate::dsl::HpMarker;
use crate::encounter::{CombatEncounter, mechanics};
use crate::game_data::Discipline;

use super::PlayerInfo;

#[derive(Debug, Clone)]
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
pub fn boss_health(enc: &CombatEncounter, disciplines: &HashMap<i64, PlayerInfo>) -> Vec<OverlayHealthEntry> {
    let Some(def) = enc.active_boss_definition() else {
        return Vec::new();
    };

    let entity_class_ids: HashSet<i64> = def
        .entities
        .iter()
        .filter(|e| e.shows_on_hp_overlay())
        .flat_map(|e| e.ids.iter().copied())
        .collect();

    let mut entries: Vec<OverlayHealthEntry> = enc
        .roster
        .npcs
        .values()
        // Only NPCs that qualified once (took damage or got a shield); sticky, so one healed back to 100% stays
        // visible
        .filter(|npc| entity_class_ids.contains(&npc.class_id) && npc.is_displayed)
        .filter(|npc| {
            !def.entity_for_id(npc.class_id)
                .is_some_and(|e| e.stays_pushed(npc.lowest_hp_pct))
        })
        .map(|npc| {
            let entity_def = def.entity_for_id(npc.class_id);
            let hp_markers = entity_def
                .map(|e| {
                    e.hp_markers
                        .iter()
                        .filter(|m| {
                            // Empty = all
                            (m.difficulties.is_empty()
                                || enc.ident.difficulty.as_ref().is_none_or(|d| {
                                    m.difficulties
                                        .iter()
                                        .any(|key| d.matches_config_key(key))
                                }))
                            // None = all sizes
                            && m.group_size.is_none_or(|req_size| {
                                enc.ident.difficulty.is_none_or(|d| d.group_size() == req_size)
                            })
                            // Empty = always shown
                            && mechanics::evaluate_conditions(enc, &m.conditions)
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            let active_shields = entity_def
                .map(|e| {
                    e.shields
                        .iter()
                        .enumerate()
                        .filter_map(|(idx, shield_def)| {
                            enc.mechanics.boss_shields.get(&(npc.log_id, e.name.clone(), idx)).map(
                                |&(remaining, effective_total)| super::ActiveShield {
                                    label: shield_def.label.clone(),
                                    remaining,
                                    total: effective_total,
                                    icon_ability_id: shield_def.icon_id(),
                                },
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            let pushes_at = entity_def.and_then(|e| e.pushes_at);

            let target_player = enc.roster.players.get(&npc.current_target_id);
            OverlayHealthEntry {
                entity_id: npc.log_id,
                name: crate::context::resolve(npc.name).to_string(),
                target_name: target_player.map(|p| crate::context::resolve(p.name).to_string()),
                target_role: disciplines
                    .get(&npc.current_target_id)
                    .or(target_player)
                    .and_then(|p| Discipline::from_guid(p.discipline_id))
                    .map(|d| d.role()),
                current: npc.current_hp,
                max: npc.max_hp,
                first_seen_at: npc.first_seen_at,
                hp_markers,
                active_shields,
                pushes_at,
            }
        })
        .collect();

    entries.sort_by_key(|a| a.first_seen_at);
    entries
}
