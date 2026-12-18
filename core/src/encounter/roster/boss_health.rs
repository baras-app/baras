use chrono::NaiveDateTime;
use hashbrown::{HashMap, HashSet};

use crate::dsl::HpMarker;
use crate::encounter::{CombatEncounter, mechanics};
use crate::game_data::Discipline;

use super::PlayerInfo;

/// Active shield state for overlay display
#[derive(Debug, Clone)]
pub struct ActiveShield {
    pub label: String,
    pub remaining: i64,
    pub total: i64,
    /// Game icon to show beside the amount (see `ShieldDefinition::icon_id`)
    pub icon_ability_id: Option<u64>,
}

/// Real-time boss health data for overlay display
#[derive(Debug, Clone, serde::Serialize)]
pub struct OverlayHealthEntry {
    /// Unique per-spawn entity id (NPC `log_id`). Disambiguates same-named entities.
    pub entity_id: i64,
    pub name: String,
    pub target_name: Option<String>,
    /// Role of the targeted player (from their discipline), when known
    #[serde(skip)]
    pub target_role: Option<crate::game_data::Role>,
    pub current: i32,
    pub max: i32,
    /// Used for sorting by encounter order (not serialized)
    #[serde(skip)]
    pub first_seen_at: Option<NaiveDateTime>,
    /// HP threshold markers from entity definition
    #[serde(skip)]
    pub hp_markers: Vec<HpMarker>,
    /// Active shields on this entity
    #[serde(skip)]
    pub active_shields: Vec<ActiveShield>,
    /// HP% threshold at which this entity is "pushed" out of combat (from entity definition)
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

    /// Whether this entity has been pushed out of combat (HP% at or below pushes_at threshold)
    pub fn is_pushed(&self) -> bool {
        self.pushes_at.is_some_and(|threshold| self.percent() <= threshold)
    }
}

/// Get boss health entries for overlay display. `disciplines` is the
/// session-level registry (source of truth for player roles); the
/// encounter's own player records are the fallback.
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
        // Only show NPCs that have qualified once (took damage or had a
        // shield applied). The flag is sticky for the encounter, so an NPC
        // healed back to 100% remains visible instead of disappearing.
        .filter(|npc| entity_class_ids.contains(&npc.class_id) && npc.is_displayed)
        .filter(|npc| {
            !def.entity_for_id(npc.class_id)
                .is_some_and(|e| e.stays_pushed(npc.lowest_hp_pct))
        })
        .map(|npc| {
            // Look up entity definition for hp_markers and shields
            let entity_def = def.entity_for_id(npc.class_id);
            let hp_markers = entity_def
                .map(|e| {
                    e.hp_markers
                        .iter()
                        .filter(|m| {
                            // Difficulty tier filter (empty = all)
                            (m.difficulties.is_empty()
                                || enc.ident.difficulty.as_ref().is_none_or(|d| {
                                    m.difficulties
                                        .iter()
                                        .any(|key| d.matches_config_key(key))
                                }))
                            // Group size filter (None = all sizes)
                            && m.group_size.is_none_or(|req_size| {
                                enc.ident.difficulty.is_none_or(|d| d.group_size() == req_size)
                            })
                            // Encounter state conditions (empty = always shown)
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
