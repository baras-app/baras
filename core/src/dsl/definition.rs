//! Boss encounter file structure and the parts of the definitions that need core
//!
//! The definition structs themselves live in `baras-types` (shared with the frontend).

use serde::{Deserialize, Serialize};

use super::{PhaseDefinition, PhaseDefinitionExt};
use crate::combat_log::Position;
use crate::dsl::triggers::{PositionConstraint, matches_position_constraints};
use crate::game_data::{Difficulty, Role};

pub use baras_types::{
    AreaType, BossEncounterDefinition, BossTimerDefinition, EncounterItem, EncounterItemKind, EntityDefinition,
    HpMarker, ShieldDefinition, ShieldHpEntry,
};

// ═══════════════════════════════════════════════════════════════════════════
// Root Config Structure
// ═══════════════════════════════════════════════════════════════════════════

/// Area header for consolidated encounter files
/// Contains area metadata for indexing and lazy loading
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AreaConfig {
    /// Display name of the area (e.g., "Dxun", "The Ravagers")
    pub name: String,

    /// SWTOR area ID for this operation/flashpoint
    /// Used to match AreaEntered signals for lazy loading
    #[serde(default, alias = "id")]
    pub area_id: i64,

    /// Type of content (operation, flashpoint, lair_boss, etc.)
    /// Used for UI grouping and determining if NPCs count as "bosses"
    #[serde(default)]
    pub area_type: AreaType,

    /// Where the operation timer starts for achievements that time from a map
    /// threshold rather than the first boss pull (e.g., Dxun, Gods, R-4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer_start: Option<OperationTimerStart>,

    /// Ends trash combat that the game never exits (e.g., Story Draxus lead-up).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat_end: Option<TrashCombatEnd>,

    /// Timed-run achievement limit in minutes. Only the operation's highest
    /// difficulty has a timed run (R-4's is Veteran because it has no Master).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_run_minutes: Option<u32>,

    /// Title the timed run awards
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_run_title: Option<String>,
}

/// Region-based operation timer start. Fires once per area visit when any
/// player's logged position satisfies every constraint. The player's position
/// is checked regardless of each constraint's `entity` field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationTimerStart {
    /// Difficulties this applies to ("story", "veteran", "master"). Empty = all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub difficulties: Vec<String>,
    /// Coordinate constraints (AND semantics).
    pub position: Vec<PositionConstraint>,
}

impl OperationTimerStart {
    pub fn matches(&self, difficulty: Option<Difficulty>, position: Position) -> bool {
        matches_position_constraints(&self.position, Some(position), Some(position))
            && (self.difficulties.is_empty()
                || difficulty.is_some_and(|d| self.difficulties.iter().any(|key| d.matches_config_key(key))))
    }
}

/// Trash combat ends when one of `final_kills` dies and the only live NPCs left
/// are `lingering` ones (NPCs the raid leaves alive that hold it in combat).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrashCombatEnd {
    /// Difficulties this applies to. Empty = all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub difficulties: Vec<String>,
    pub final_kills: Vec<i64>,
    pub lingering: Vec<i64>,
}

impl TrashCombatEnd {
    pub fn applies_to(&self, difficulty: Option<Difficulty>) -> bool {
        self.difficulties.is_empty()
            || difficulty.is_some_and(|d| self.difficulties.iter().any(|key| d.matches_config_key(key)))
    }
}

/// Root structure for boss config files (TOML)
/// A file can contain one or more boss definitions.
///
/// New format includes `[area]` header:
/// ```toml
/// [area]
/// name = "Dxun"
/// area_id = 833571547775792
///
/// [[boss]]
/// id = "red"
/// ...
/// ```
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BossConfig {
    /// Area metadata (new consolidated format)
    #[serde(default)]
    pub area: Option<AreaConfig>,

    /// Boss encounter definitions in this file
    #[serde(default, rename = "boss")]
    pub bosses: Vec<BossEncounterDefinition>,
}

// ═══════════════════════════════════════════════════════════════════════════
// Core-side behavior of the shared definition types
// ═══════════════════════════════════════════════════════════════════════════

pub(crate) trait ShieldDefinitionExt {
    /// Resolve the effective shield HP for the given encounter difficulty.
    ///
    /// Checks `hp` entries in order (first match wins) before falling back
    /// to `total`. Matching mirrors the timer difficulty/group_size logic:
    /// both `difficulties` and `group_size` must agree when specified.
    fn effective_total(&self, difficulty: Option<Difficulty>) -> i64;
}

impl ShieldDefinitionExt for ShieldDefinition {
    fn effective_total(&self, difficulty: Option<Difficulty>) -> i64 {
        let Some(diff) = difficulty else {
            return self.total;
        };
        for entry in &self.hp {
            if let Some(req_size) = entry.group_size
                && diff.group_size() != req_size
            {
                continue;
            }
            if !entry.difficulties.is_empty() && !entry.difficulties.iter().any(|d| diff.matches_config_key(d)) {
                continue;
            }
            return entry.total;
        }
        self.total
    }
}

pub(crate) trait BossTimerDefinitionExt {
    /// Convert to a full TimerDefinition with boss context.
    ///
    /// Fills in the `area_ids` and `boss` fields from the parent encounter.
    /// Uses area_id for reliable matching (area_name kept for logging/fallback).
    fn to_timer_definition(
        &self,
        area_id: i64,
        area_name: &str,
        boss_name: &str,
        boss_id: &str,
    ) -> crate::timers::TimerDefinition;
}

impl BossTimerDefinitionExt for BossTimerDefinition {
    fn to_timer_definition(
        &self,
        area_id: i64,
        area_name: &str,
        boss_name: &str,
        boss_id: &str,
    ) -> crate::timers::TimerDefinition {
        crate::timers::TimerDefinition {
            id: self.id.clone(),
            name: self.display_text.clone().unwrap_or_else(|| self.name.clone()),
            own_name: self.name.clone(),
            enabled: self.enabled,
            trigger: self.trigger.clone(),
            duration_secs: self.duration_secs,
            is_alert: self.is_alert,
            can_be_refreshed: self.can_be_refreshed,
            retrigger_lockout_secs: self.retrigger_lockout_secs,
            repeats: self.repeats,
            color: self.color,
            show_on_raid_frames: self.show_on_raid_frames,
            show_at_secs: self.show_at_secs,
            display_targets: self.display_targets.clone(),
            alert_on: self.alert_on,
            alert_at_secs: self.alert_at_secs,
            alert_text: self.alert_text.clone(),
            alert_countdown_secs: self.alert_countdown_secs,
            audio: self.audio.clone(),
            triggers_timer: self.chains_to.clone(),
            cancel_trigger: self.cancel_trigger.clone(),
            // Context from parent boss encounter
            area_ids: vec![area_id],
            encounters: vec![area_name.to_string()], // Kept for logging/legacy
            boss: Some(boss_name.to_string()),
            boss_definition_id: Some(boss_id.to_string()),
            difficulties: self
                .difficulties
                .iter()
                .map(|d| strip_group_size_suffix(d).to_string())
                .collect(),
            group_size: self
                .group_size
                .or_else(|| infer_group_size_from_difficulties(&self.difficulties)),
            conditions: self.conditions.clone(),
            phases: self.phases.clone(),
            counter_condition: self.counter_condition.clone(),
            // Boss timers default to single-instance (per_target = false)
            per_target: self.per_target,
            per_source: self.per_source,
            icon_ability_id: self.icon_ability_id,
            wait_for_ability: self.wait_for_ability.clone(),
            hold_on_near_tie: self.hold_on_near_tie,
            window_gcds: self.window_gcds,
            moves_timer: self.moves_timer.clone(),
            default_roles: self
                .roles
                .iter()
                .filter_map(|r| {
                    [Role::Tank, Role::Healer, Role::Dps]
                        .into_iter()
                        .find(|x| x.as_str() == r)
                })
                .collect(),
        }
    }
}

/// Strip group size suffix from a difficulty key (e.g., "veteran_8" -> "veteran")
fn strip_group_size_suffix(key: &str) -> &str {
    for suffix in ["_8", "_16", "_4"] {
        if let Some(base) = key.strip_suffix(suffix)
            && matches!(base, "story" | "veteran" | "master")
        {
            return base;
        }
    }
    key
}

/// Infer group_size from legacy compound difficulty keys (e.g., ["veteran_8"] -> Some(8))
fn infer_group_size_from_difficulties(difficulties: &[String]) -> Option<u8> {
    let mut found: Option<u8> = None;
    for d in difficulties {
        for (suffix, size) in [("_8", 8u8), ("_16", 16), ("_4", 4)] {
            if d.ends_with(suffix) {
                let base = &d[..d.len() - suffix.len()];
                if matches!(base, "story" | "veteran" | "master") {
                    if found.is_some() && found != Some(size) {
                        return None; // Mixed sizes, can't infer
                    }
                    found = Some(size);
                }
            }
        }
    }
    found
}

pub(crate) trait BossEncounterDefinitionExt {
    /// Get the initial phase (triggered by CombatStart) for the given difficulty.
    /// Disabled phases and phases scoped to other difficulties are skipped.
    fn initial_phase(&self, difficulty: Option<Difficulty>) -> Option<&PhaseDefinition>;
}

impl BossEncounterDefinitionExt for BossEncounterDefinition {
    fn initial_phase(&self, difficulty: Option<Difficulty>) -> Option<&PhaseDefinition> {
        self.phases
            .iter()
            .find(|p| p.is_active_for(difficulty) && p.start_trigger.contains_combat_start())
    }
}

#[cfg(test)]
mod timer_start_tests {
    use super::*;
    use std::path::Path;

    fn pos(x: f32, y: f32, z: f32) -> Position {
        Position { x, y, z, facing: 0.0 }
    }

    fn timer_start(file: &str) -> OperationTimerStart {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../definitions/encounters/operations")
            .join(file);
        crate::dsl::load_area_config(&path)
            .expect("parse")
            .and_then(|a| a.timer_start)
            .expect("[area.timer_start] present")
    }

    #[test]
    fn window_gcds_is_optional() {
        let parse = |extra: &str| -> BossTimerDefinition {
            toml::from_str(&format!(
                "id = \"t\"\nname = \"T\"\nduration_secs = 10\n{extra}trigger = {{ type = \"combat_start\" }}\n"
            ))
            .expect("parse")
        };
        assert_eq!(parse("").window_gcds, None);
        assert_eq!(parse("window_gcds = 2\n").window_gcds, Some(2.0));
    }

    /// Coordinates below are from live logs (see PR feature/dxun-gods-r4-timers).
    #[test]
    fn r4_start_line_veteran_only() {
        let t = timer_start("r4_anomaly.toml");
        let vm = Some(Difficulty::Veteran8);
        assert!(t.matches(vm, pos(286.10, 14.86, 427.36)));
        for safe in [
            pos(355.53, 17.67, 427.10),
            pos(292.89, 15.91, 427.10),
            pos(288.22, 15.46, 427.35),
        ] {
            assert!(!t.matches(vm, safe));
        }
        assert!(!t.matches(vm, pos(257.13, 10.68, 397.45)), "lower elevator level");
        assert!(!t.matches(Some(Difficulty::Master8), pos(286.10, 14.86, 427.36)));
        assert!(!t.matches(None, pos(286.10, 14.86, 427.36)));
    }

    #[test]
    fn gods_teleporter_master_only() {
        let t = timer_start("gods_from_the_machine.toml");
        let mm = Some(Difficulty::Master16);
        for dest in [pos(815.07, 1837.49, 234.74), pos(815.29, 1850.91, 232.44)] {
            assert!(t.matches(mm, dest));
        }
        for other in [pos(63.84, 1553.43, 229.61), pos(818.56, 1891.32, 232.43)] {
            assert!(!t.matches(mm, other));
        }
        assert!(!t.matches(Some(Difficulty::Story8), pos(815.07, 1837.49, 234.74)));
    }

    #[test]
    fn dxun_corridor_master_only() {
        let t = timer_start("dxun.toml");
        let mm = Some(Difficulty::Master8);
        for crossed in [
            pos(-337.78, 133.43, 0.40),
            pos(-334.27, 135.01, 0.0),
            pos(-331.38, 143.21, 1.01),
        ] {
            assert!(t.matches(mm, crossed));
        }
        for safe in [
            pos(-347.05, 153.49, -0.09),
            pos(-351.65, 154.32, 0.18),
            pos(-347.04, 156.62, 0.06),
        ] {
            assert!(!t.matches(mm, safe));
        }
        assert!(!t.matches(Some(Difficulty::Veteran8), pos(-337.78, 133.43, 0.40)));
        // Inside the corridor box but on the safe side of the diagonal.
        assert!(!t.matches(mm, pos(-365.0, 148.0, 0.0)));
        assert!(!t.matches(mm, pos(-340.0, 151.0, 0.0)));
    }
}

#[cfg(test)]
mod push_tests {
    use super::EntityDefinition;

    fn entity(toml: &str) -> EntityDefinition {
        toml::from_str(&format!("name = \"Lorrick\"\nids = [1]\n{toml}")).expect("entity")
    }

    #[test]
    fn a_pushed_entity_returns_unless_flagged() {
        // Default: the bar follows current HP, as before
        let returns = entity("pushes_at = 10.0");
        assert!(returns.can_return);
        assert!(!returns.stays_pushed(8.0));
        // can_return = false: once pushed this pull, the bar stays off
        let stays = entity("pushes_at = 10.0\ncan_return = false");
        assert!(stays.stays_pushed(8.0));
        assert!(!stays.stays_pushed(50.0));
        assert!(!entity("can_return = false").stays_pushed(0.0));
    }
}
