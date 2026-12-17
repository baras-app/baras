//! Boss encounter definition types
//!
//! Definitions are loaded from TOML config files and describe boss encounters
//! with their phases, counters, timers, and challenges.

use hashbrown::HashSet;
use serde::{Deserialize, Deserializer, Serialize};

use super::{ChallengeDefinition, Condition, CounterCondition, CounterDefinition, PhaseDefinition, Trigger};
use crate::combat_log::Position;
use crate::dsl::audio::AudioConfig;
use crate::dsl::triggers::{PositionConstraint, matches_position_constraints};
use crate::game_data::{Difficulty, Role};
use baras_types::{AlertTrigger, EffectSelector};

// ═══════════════════════════════════════════════════════════════════════════
// Root Config Structure
// ═══════════════════════════════════════════════════════════════════════════

/// Type of content area (used for UI grouping and boss DPS tracking)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AreaType {
    /// Raid/operation (8 or 16 player)
    #[default]
    Operation,
    /// Flashpoint (4 player)
    Flashpoint,
    /// World boss / lair boss
    LairBoss,
    /// Training dummy (parsing area)
    TrainingDummy,
    /// Open world content (heroics, dailies, etc.)
    OpenWorld,
}

impl AreaType {
    /// Convert to category string for UI grouping
    pub fn to_category(&self) -> &'static str {
        match self {
            AreaType::Operation => "operations",
            AreaType::Flashpoint => "flashpoints",
            AreaType::LairBoss => "lair_bosses",
            AreaType::TrainingDummy => "other",
            AreaType::OpenWorld => "open_world",
        }
    }
}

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
// Entity Definition (NPCs in the encounter)
// ═══════════════════════════════════════════════════════════════════════════

/// HP threshold marker for visual display on boss health bar
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HpMarker {
    /// HP percentage where this marker appears (0.0-100.0)
    pub hp_percent: f32,
    /// Short label (e.g., "Burn", "Adds")
    pub label: String,
    /// Difficulty tiers this marker applies to (e.g., ["veteran", "master"]).
    /// Empty = all difficulties.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub difficulties: Vec<String>,
    /// Group size this marker applies to (None = all sizes, Some(8) = 8-man only, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_size: Option<u8>,
    /// Encounter state conditions that must ALL be true for this marker to appear.
    /// Empty = always shown (subject to difficulty/group_size filters above).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<Condition>,
}

/// Per-difficulty HP entry for a shield.
///
/// Entries are evaluated in order; the first match wins.
/// Both `difficulties` and `group_size` must match when specified.
/// Omitting a field means "any" for that dimension.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShieldHpEntry {
    /// Difficulty tiers this entry applies to (e.g., ["veteran", "master"]).
    /// Supports compound keys like "veteran_8". Empty = all difficulties.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub difficulties: Vec<String>,

    /// Group size this entry applies to (None = all sizes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_size: Option<u8>,

    /// Shield HP for this difficulty/group combination.
    pub total: i64,
}

/// Shield mechanic definition for a boss entity.
///
/// Define HP values per difficulty/group-size using the `hp` vec.
/// Entries are evaluated in order; first match wins.
///
/// Example TOML:
/// ```toml
/// [[boss.entities.shields]]
/// label = "Voltinator"
/// start_trigger = { type = "effect_applied", effects = [4310755595780426] }
/// end_trigger   = { type = "effect_removed", effects = [4310755595780426] }
///
/// [[boss.entities.shields.hp]]
/// total = 1428519   # applies to all difficulties/sizes (no filter)
///
/// [[boss.entities.shields.hp]]
/// difficulties = ["veteran", "master"]
/// group_size = 16
/// total = 2100000
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShieldDefinition {
    /// Display label.
    pub label: String,

    /// Trigger that activates the shield.
    /// Supports the full Trigger enum including AnyOf.
    pub start_trigger: Trigger,

    /// Trigger that deactivates the shield.
    /// Supports the full Trigger enum including AnyOf.
    pub end_trigger: Trigger,

    /// Fallback shield HP when no `hp` entry matches (defaults to 0).
    /// Prefer defining explicit `hp` entries instead of relying on this.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_i64")]
    pub total: i64,

    /// Per-difficulty/group-size HP definitions.
    /// Evaluated in order; first matching entry wins.
    /// Falls back to `total` (default 0) if no entry matches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hp: Vec<ShieldHpEntry>,

    /// Ability/effect ID whose game icon is shown beside the shield amount on
    /// the HP bar. Falls back to the first effect ID in `start_trigger`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_ability_id: Option<u64>,
}

impl ShieldDefinition {
    /// Icon ID to render: explicit `icon_ability_id`, else the first effect
    /// ID selector in `start_trigger` (mirrors effect-definition auto-detect).
    pub fn icon_id(&self) -> Option<u64> {
        self.icon_ability_id.or_else(|| match &self.start_trigger {
            Trigger::EffectApplied { effects, .. } | Trigger::EffectRemoved { effects, .. } => {
                effects.iter().find_map(|sel| match sel {
                    EffectSelector::Id(id) => Some(*id),
                    EffectSelector::Name(_) => None,
                })
            }
            _ => None,
        })
    }

    /// Resolve the effective shield HP for the given encounter difficulty.
    ///
    /// Checks `hp` entries in order (first match wins) before falling back
    /// to `total`. Matching mirrors the timer difficulty/group_size logic:
    /// both `difficulties` and `group_size` must agree when specified.
    pub fn effective_total(&self, difficulty: Option<Difficulty>) -> i64 {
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

/// Definition of an NPC entity in the encounter (boss or add).
/// Entities are defined once and referenced by name in triggers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityDefinition {
    /// Display name (also used for trigger references)
    pub name: String,

    /// NPC class IDs across all difficulty modes
    /// Include all variants: SM8, HM8, SM16, HM16/NiM
    #[serde(default)]
    pub ids: Vec<i64>,

    /// Whether this is a boss entity (for health bars, DPS tracking)
    #[serde(default)]
    pub is_boss: bool,

    /// Whether this entity triggers encounter detection when seen.
    /// Defaults to `is_boss` value if not specified.
    /// Use `triggers_encounter = true` with `is_boss = false` for entities
    /// that should load the encounter but not show on the health bar.
    #[serde(default)]
    pub triggers_encounter: Option<bool>,

    /// Whether killing this entity ends the encounter
    #[serde(default)]
    pub is_kill_target: bool,

    /// Whether to show this entity on the Boss HP overlay.
    /// Defaults to `is_boss` value if not specified.
    /// Use to hide invincible boss phases or show important non-boss adds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_on_hp_overlay: Option<bool>,

    /// HP threshold markers for visual display on the health bar
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hp_markers: Vec<HpMarker>,

    /// Shield mechanic definitions
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "deserialize_shields_lossy"
    )]
    pub shields: Vec<ShieldDefinition>,

    /// HP percentage at which this entity is "pushed" out of combat.
    /// The entity doesn't die but is no longer participating — its health bar
    /// is removed from the Boss HP overlay when HP drops to or below this %.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pushes_at: Option<f32>,

    /// Whether a pushed entity's bar comes back if it heals above `pushes_at`.
    /// False: once pushed during the pull, it stays off the Boss HP overlay.
    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub can_return: bool,

    /// Only one live instance of this entity can exist per pull. Seeing a
    /// second live instance mid-encounter means the boss reset (e.g. Zorn &
    /// Toth pulled with a player outside the arena), which splits the
    /// encounter since no wipe/victory would otherwise end it.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub single_instance: bool,
}

/// Deserialize a `Vec<ShieldDefinition>` lossily: entries that fail to parse
/// are warned about and skipped rather than failing the entire file.
/// This provides forward/backward compatibility when the shield format changes.
fn deserialize_shields_lossy<'de, D>(deserializer: D) -> Result<Vec<ShieldDefinition>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw: Vec<toml::Value> = Vec::deserialize(deserializer)?;
    let mut shields = Vec::with_capacity(raw.len());
    for value in raw {
        match ShieldDefinition::deserialize(value.clone()) {
            Ok(shield) => shields.push(shield),
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    "Skipping shield entry that failed to parse (old format or invalid config)"
                );
            }
        }
    }
    Ok(shields)
}

impl EntityDefinition {
    /// Pushed for the rest of the pull: `can_return` is off and the entity's
    /// lowest HP% this pull reached `pushes_at`
    pub fn stays_pushed(&self, lowest_hp_pct: f32) -> bool {
        !self.can_return && self.pushes_at.is_some_and(|t| lowest_hp_pct <= t)
    }

    /// Check if an NPC ID matches this entity
    pub fn matches_id(&self, id: i64) -> bool {
        self.ids.contains(&id)
    }

    /// Whether this entity triggers encounter detection.
    /// Defaults to `is_boss` if not explicitly set.
    pub fn triggers_encounter(&self) -> bool {
        self.triggers_encounter.unwrap_or(self.is_boss)
    }

    /// Whether this entity should show on the Boss HP overlay.
    /// Defaults to `is_boss` if not explicitly set.
    pub fn shows_on_hp_overlay(&self) -> bool {
        self.show_on_hp_overlay.unwrap_or(self.is_boss)
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Boss Encounter Definition
// ═══════════════════════════════════════════════════════════════════════════

/// Definition of a boss encounter (e.g., "Dread Guard", "Brontes")
/// Uses an entity roster pattern: define NPCs once, reference by name.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BossEncounterDefinition {
    /// Unique identifier (e.g., "apex_vanguard")
    pub id: String,

    /// Display name
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,

    /// Whether this boss definition is enabled.
    /// Disabled bosses are skipped for encounter detection and timer loading.
    /// Useful in custom overlays to completely disable a bundled boss definition.
    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub enabled: bool,

    /// Area name as it appears in the game log (for display/logging)
    /// E.g., "Dxun - The CI-004 Facility", "Blood Hunt"
    /// In consolidated format, this is populated from the [area] header
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub area_name: String,

    /// Area ID from game (primary matching key - more reliable than name)
    /// In consolidated format, this is populated from the [area] header
    #[serde(default, skip_serializing_if = "is_zero")]
    pub area_id: i64,

    /// Content type for this encounter (Operation, Flashpoint, etc.)
    /// In consolidated format, this is populated from the [area] header
    #[serde(default)]
    pub area_type: AreaType,

    /// Difficulties this boss config applies to (empty = all)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub difficulties: Vec<String>,

    /// Entity roster: all NPCs relevant to this encounter
    /// Define once with IDs, reference by name in triggers
    #[serde(default, alias = "entity", skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<EntityDefinition>,

    /// Optional trigger that replaces entity-ID-based encounter detection.
    /// Supported variants: effect_applied, effect_removed, ability_cast, damage_taken, threat_modified.
    /// When absent, detection falls back to entity class ID matching as usual.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encounter_trigger: Option<super::triggers::Trigger>,

    /// Activates this boss if no boss has been detected within this many seconds of combat start.
    /// Useful for encounters that can only be identified by the absence of another trigger
    /// (e.g. Dxun 3 add rush fires only when Dxun 2's specific threat_modified value never appears).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encounter_trigger_fallback_secs: Option<f32>,

    /// Replay maps: one entry per floor or room the fight uses
    #[serde(default, alias = "map", skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<baras_types::MapDefinition>,

    /// Images of the area's map pages this boss is fought on (`just bake-boss-maps`).
    /// Without own `maps`, the replay draws the boss on these instead of on
    /// every page of the area; empty = every page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub map_pages: Vec<String>,

    // ─── Mechanics ───────────────────────────────────────────────────────────
    /// Phase definitions
    #[serde(default, alias = "phase", skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<PhaseDefinition>,

    /// Counter definitions
    #[serde(default, alias = "counter", skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<CounterDefinition>,

    /// Boss-specific timers
    #[serde(default, rename = "timer", skip_serializing_if = "Vec::is_empty")]
    pub timers: Vec<BossTimerDefinition>,

    /// Challenge definitions for tracking metrics
    #[serde(default, alias = "challenge", skip_serializing_if = "Vec::is_empty")]
    pub challenges: Vec<ChallengeDefinition>,

    // ─── Notes ────────────────────────────────────────────────────────────────
    /// User notes for this encounter (Markdown formatted)
    /// Displayed on the Notes overlay when this encounter is active
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,

    // ─── Victory Trigger (for special encounters) ────────────────────────────
    /// Decides success: when set, the pull is a kill only if this fired (kill
    /// targets no longer decide it). Fires on a matching event, or for a
    /// `combat_end` branch, once the encounter has ended for good. Pull
    /// boundaries are untouched unless `hold_combat_until_victory` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub victory_trigger: Option<super::triggers::Trigger>,

    /// Keep the pull open until the victory trigger fires: ExitCombat, the
    /// inactivity timeout and re-entering combat don't end it (a medcenter
    /// revive or a full wipe still does). For fights that drop combat mid-pull
    /// (e.g. Coratanni's two ships).
    #[serde(
        default,
        alias = "has_victory_trigger",
        skip_serializing_if = "crate::serde_defaults::is_false"
    )]
    pub hold_combat_until_victory: bool,

    /// Difficulties the victory trigger applies to (empty = all difficulties).
    /// Used for encounters like Trandoshan Squad where victory conditions differ by difficulty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub victory_trigger_difficulties: Vec<String>,

    /// The victory trigger can fire before the fight is settled (the Ultimate
    /// Hunter reaches his health floor, then casts a raid-wide kill): a group
    /// left with nobody standing has wiped, whatever fired before or after.
    /// Off by default, where a group may die after a real kill (e.g. to leave
    /// a combat that adds keep alive).
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub wipe_revokes_victory: bool,

    /// State conditions that must be satisfied for the victory trigger to fire.
    /// Implicitly AND'd — all conditions must be true.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub victory_conditions: Vec<Condition>,

    // ─── Parsely ─────────────────────────────────────────────────────────────
    /// Boss slug on parsely.io (`/api/names`), for percentile ratings
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsely_slug: Option<String>,

    // ─── Final Boss ──────────────────────────────────────────────────────────
    /// Whether this is the final boss of an operation.
    /// When the final boss is killed, the operations timer is automatically stopped.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_final_boss: bool,

    /// No mechanic on this fight kills without logging damage or naming an NPC,
    /// so a death nothing explains is a /stuck (mass deaths within 2s excepted)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub unexplained_deaths_are_stuck: bool,

    /// Secret / bonus boss (Hateful Entity, Dreadful Entity): not part of a
    /// clear, not counted in the operation's boss total.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_optional_boss: bool,

    #[serde(skip)]
    pub all_npc_ids: HashSet<i64>,

    /// Generated boss model beside the definition file, when one ships (set by the loader)
    #[serde(skip)]
    pub model_path: Option<std::path::PathBuf>,
}

fn is_zero(v: &i64) -> bool {
    *v == 0
}

impl Default for BossEncounterDefinition {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            enabled: true,
            area_name: String::new(),
            area_id: 0,
            area_type: AreaType::default(),
            difficulties: Vec::new(),
            entities: Vec::new(),
            encounter_trigger: None,
            encounter_trigger_fallback_secs: None,
            maps: Vec::new(),
            map_pages: Vec::new(),
            phases: Vec::new(),
            counters: Vec::new(),
            timers: Vec::new(),
            challenges: Vec::new(),
            notes: None,
            victory_trigger: None,
            hold_combat_until_victory: false,
            victory_trigger_difficulties: Vec::new(),
            wipe_revokes_victory: false,
            victory_conditions: Vec::new(),
            is_final_boss: false,
            unexplained_deaths_are_stuck: false,
            parsely_slug: None,
            is_optional_boss: false,
            all_npc_ids: HashSet::new(),
            model_path: None,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Boss Timer Definition
// ═══════════════════════════════════════════════════════════════════════════

/// Timer definition embedded in boss configs.
///
/// This is a thin wrapper around TimerDefinition with different serde defaults:
/// - `source` and `target` default to `Any` (boss abilities come from NPCs)
/// - `encounters` and `boss` are implicit from parent context
///
/// Use `to_timer_definition()` to convert with full context.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossTimerDefinition {
    /// Unique identifier (auto-generated from name if empty)
    pub id: String,

    /// Display name (used for ID generation, must be unique within encounter)
    pub name: String,

    /// Optional in-game display text (defaults to name if not set)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_text: Option<String>,

    /// Free-text note shown in the editor only; never read at runtime
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,

    /// What triggers this timer (includes source/target filters)
    pub trigger: crate::timers::TimerTrigger,

    /// Duration in seconds (0 = instant, use with is_alert)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_f32")]
    pub duration_secs: f32,

    /// If true, fires as instant alert (no countdown bar)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_alert: bool,

    /// When to fire an alert: on timer start, on timer expire, or never
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_alert_trigger_none")]
    pub alert_on: AlertTrigger,

    /// Custom alert text (None = use timer name)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_text: Option<String>,

    /// When `alert_on == Countdown`, the trailing window (in seconds, 0..10)
    /// during which the live-updating alert is shown. None disables Countdown
    /// even if alert_on is set to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_countdown_secs: Option<f32>,

    /// Display color [R, G, B, A]
    #[serde(
        default = "crate::serde_defaults::default_timer_color",
        skip_serializing_if = "crate::serde_defaults::is_default_timer_color"
    )]
    pub color: [u8; 4],

    /// Optional ability ID for icon display on the timer bar.
    /// When set, the corresponding ability icon is shown at the left of the bar.
    /// Not auto-filled from trigger because the trigger ability often differs
    /// from the ability the timer represents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_ability_id: Option<u64>,

    /// State conditions that must be satisfied for this timer to be active.
    /// Implicitly AND'd — all conditions must be true.
    /// Replaces the old `phases` and `counter_condition` fields (which are still
    /// accepted for backward compatibility but merged into conditions at runtime).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<Condition>,

    /// DEPRECATED: Use `conditions` with `phase_active` instead.
    /// Only active during these phases (empty = all phases).
    /// Kept for backward compatibility — merged into conditions at runtime.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_empty_vec")]
    pub phases: Vec<String>,

    /// DEPRECATED: Use `conditions` with `counter_compare` instead.
    /// Only active when counter meets condition.
    /// Kept for backward compatibility — merged into conditions at runtime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_condition: Option<CounterCondition>,

    /// Difficulties this timer applies to
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_empty_vec")]
    pub difficulties: Vec<String>,

    /// Group size filter (None = all sizes, Some(8) = 8-man only, Some(16) = 16-man only)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_size: Option<u8>,

    /// Whether timer is enabled
    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub enabled: bool,

    /// Reset duration when triggered again
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub can_be_refreshed: bool,

    /// Ignore this timer's own trigger for this many seconds after it last fired (alerts included)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrigger_lockout_secs: Option<f32>,

    /// Number of repeats after initial (0 = no repeat)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_u8")]
    pub repeats: u8,

    /// Timer to start when this one expires
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chains_to: Option<String>,

    /// Cancel this timer when this trigger fires
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancel_trigger: Option<crate::timers::TimerTrigger>,

    /// Alert when this many seconds remain
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_at_secs: Option<f32>,

    /// Show on raid frames instead of timer bar
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub show_on_raid_frames: bool,

    /// Only show when remaining time is at or below this threshold (0 = always show)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_f32")]
    pub show_at_secs: f32,

    /// Which overlays should display this timer.
    ///
    /// A single timer can be shown on multiple overlays simultaneously.
    /// Backwards-compatible with the legacy `display_target = "..."` single-value
    /// form. `"none"` / `[]` deserializes to an empty Vec, while a missing field
    /// defaults to `[TimersA]` to match pre-multi-target behavior — bundled and
    /// user-authored TOMLs that never set this field used to render on TimersA.
    ///
    /// Always serialized (no `skip_serializing_if`) so an explicit empty Vec
    /// authored by the user is preserved instead of being treated as "missing"
    /// and re-defaulted to `[TimersA]` on the next load.
    #[serde(
        default = "crate::timers::TimerDisplayTarget::default_list",
        alias = "display_target",
        deserialize_with = "baras_types::deserialize_display_targets"
    )]
    pub display_targets: Vec<crate::timers::TimerDisplayTarget>,

    // ─── Audio ───────────────────────────────────────────────────────────────
    /// Audio configuration (alerts, countdown, custom sounds)
    #[serde(default, skip_serializing_if = "AudioConfig::is_default")]
    pub audio: AudioConfig,

    // ─── Advanced ────────────────────────────────────────────────────────────
    /// If true, create separate timer instances per target (e.g., for tracking
    /// individual player debuffs). Defaults to false for boss timers, meaning
    /// only one instance can be active at a time regardless of target.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub per_target: bool,

    /// Separate instance per caster; wins over `per_target`. Canceled when that caster dies
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub per_source: bool,

    /// Role filter for API responses (populated from preferences, not saved to TOML)
    #[serde(default)]
    pub roles: Vec<String>,

    /// Ability ids (one per NPC tier) whose predicted cast this timer's zero follows.
    /// Such a timer is display only: it may not drive phases, counters or conditions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wait_for_ability: Vec<u64>,

    /// A near tie in the model's forecast (a higher-priority ability may go first) never moves the
    /// bar earlier, only later. Only with `wait_for_ability`
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub hold_on_near_tie: bool,

    /// Width of the outlined "could land now" zone before the bar's zero, in boss GCDs (1.5s).
    /// Model-driven bars default to 1; a fixed timer draws one only when this is set
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_gcds: Option<f32>,

    /// Instead of showing its own bar, move the end of these running timers to now + this timer's
    /// duration (a cast that fixes the timing late in a long bar). The moved bar keeps its fill
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves_timer: Vec<String>,
}

impl BossTimerDefinition {
    /// Convert to a full TimerDefinition with boss context.
    ///
    /// Fills in the `area_ids` and `boss` fields from the parent encounter.
    /// Uses area_id for reliable matching (area_name kept for logging/fallback).
    pub fn to_timer_definition(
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

// ═══════════════════════════════════════════════════════════════════════════
// Impl Blocks
// ═══════════════════════════════════════════════════════════════════════════

impl BossEncounterDefinition {
    // ─── Entity Roster Methods ───────────────────────────────────────────────

    /// Get an entity by name (case-insensitive)
    pub fn entity_by_name(&self, name: &str) -> Option<&EntityDefinition> {
        self.entities.iter().find(|e| e.name.eq_ignore_ascii_case(name))
    }

    /// Get the entity that contains a given NPC ID
    pub fn entity_for_id(&self, id: i64) -> Option<&EntityDefinition> {
        self.entities.iter().find(|e| e.ids.contains(&id))
    }

    /// Get all boss entities (is_boss = true) for health bar display
    pub fn boss_entities(&self) -> impl Iterator<Item = &EntityDefinition> {
        self.entities.iter().filter(|e| e.is_boss)
    }

    /// Get all entities that should show on the HP overlay
    pub fn hp_overlay_entities(&self) -> impl Iterator<Item = &EntityDefinition> {
        self.entities.iter().filter(|e| e.shows_on_hp_overlay())
    }

    /// Get all NPC IDs that trigger encounter detection
    pub fn encounter_trigger_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.entities
            .iter()
            .filter(|e| e.triggers_encounter())
            .flat_map(|e| e.ids.iter().copied())
    }

    /// Get all NPC IDs for boss entities only (for health bar tracking)
    pub fn boss_npc_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.entities
            .iter()
            .filter(|e| e.is_boss)
            .flat_map(|e| e.ids.iter().copied())
    }

    /// Get all NPC IDs from all entities (for trigger matching)
    pub fn all_entity_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.entities.iter().flat_map(|e| e.ids.iter().copied())
    }

    /// Resolve an entity reference to its NPC IDs
    /// Returns None if entity not found
    pub fn resolve_entity_ids(&self, entity_name: &str) -> Option<Vec<i64>> {
        self.entity_by_name(entity_name).map(|e| e.ids.clone())
    }

    /// Get kill target entities
    pub fn kill_targets(&self) -> impl Iterator<Item = &EntityDefinition> {
        self.entities.iter().filter(|e| e.is_kill_target)
    }

    // ─── Phase/Counter Methods ───────────────────────────────────────────────

    /// Get the initial phase (triggered by CombatStart) for the given difficulty.
    /// Disabled phases and phases scoped to other difficulties are skipped.
    pub fn initial_phase(&self, difficulty: Option<Difficulty>) -> Option<&PhaseDefinition> {
        self.phases
            .iter()
            .find(|p| p.is_active_for(difficulty) && p.start_trigger.contains_combat_start())
    }

    /// Check if this encounter is for the given area
    pub fn matches_area(&self, area_name: &str) -> bool {
        self.area_name.eq_ignore_ascii_case(area_name)
    }

    pub fn build_indexes(&mut self) {
        self.all_npc_ids = self.entities.iter().flat_map(|e| e.ids.iter().copied()).collect();
        self.validate_triggers();
    }

    /// Validate that triggers are used in supported contexts.
    /// Logs warnings for trigger/system combinations that will silently never fire.
    fn validate_triggers(&self) {
        // Validate counter triggers
        for counter in &self.counters {
            let triggers: &[(&str, &crate::dsl::Trigger)] =
                &[("increment_on", &counter.increment_on), ("reset_on", &counter.reset_on)];
            for (field, trigger) in triggers {
                if let Some(kind) = trigger.contains_unsupported_for_counters_phases() {
                    tracing::warn!(
                        boss = %self.id,
                        counter = %counter.id,
                        field = %field,
                        trigger_type = %kind,
                        "Counter trigger type is not supported (only works for timers) and will never fire"
                    );
                }
            }
            if let Some(ref dec_trigger) = counter.decrement_on
                && let Some(kind) = dec_trigger.contains_unsupported_for_counters_phases()
            {
                tracing::warn!(
                    boss = %self.id,
                    counter = %counter.id,
                    field = "decrement_on",
                    trigger_type = %kind,
                    "Counter trigger type is not supported (only works for timers) and will never fire"
                );
            }
        }

        // Validate phase triggers
        for phase in &self.phases {
            if let Some(kind) = phase.start_trigger.contains_unsupported_for_counters_phases() {
                tracing::warn!(
                    boss = %self.id,
                    phase = %phase.id,
                    field = "start_trigger",
                    trigger_type = %kind,
                    "Phase trigger type is not supported (only works for timers) and will never fire"
                );
            }
            if let Some(ref end_trigger) = phase.end_trigger
                && let Some(kind) = end_trigger.contains_unsupported_for_counters_phases()
            {
                tracing::warn!(
                    boss = %self.id,
                    phase = %phase.id,
                    field = "end_trigger",
                    trigger_type = %kind,
                    "Phase trigger type is not supported (only works for timers) and will never fire"
                );
            }
        }

        // Validate victory trigger
        if let Some(ref trigger) = self.victory_trigger
            && let Some(kind) = trigger.contains_unsupported_for_victory()
        {
            tracing::warn!(
                boss = %self.id,
                field = "victory_trigger",
                trigger_type = %kind,
                "Victory trigger type is not supported and will never fire"
            );
        }

        if self.hold_combat_until_victory && self.victory_trigger.is_none() {
            tracing::warn!(
                boss = %self.id,
                "hold_combat_until_victory without a victory_trigger never releases the pull"
            );
        }

        for name in self.victory_conditions.iter().flat_map(Condition::entity_names) {
            if !self.entities.iter().any(|e| e.name == name) {
                tracing::warn!(
                    boss = %self.id,
                    field = "victory_conditions",
                    entity = %name,
                    "names no entity of this boss"
                );
            }
        }

        // Validate shield triggers
        for entity in &self.entities {
            for shield in &entity.shields {
                for (field, trigger) in [
                    ("start_trigger", &shield.start_trigger),
                    ("end_trigger", &shield.end_trigger),
                ] {
                    if let Some(kind) = trigger.contains_unsupported_for_shields() {
                        tracing::warn!(
                            boss = %self.id,
                            entity = %entity.name,
                            shield = %shield.label,
                            field = %field,
                            trigger_type = %kind,
                            "Shield trigger type will never fire (CombatStart/TimeElapsed are not evaluated for shields)"
                        );
                    }
                }
            }
        }
    }

    /// Check if any entity in this encounter has the given NPC class ID
    pub fn matches_npc_id(&self, npc_id: i64) -> bool {
        self.all_npc_ids.contains(&npc_id)
    }

    /// Returns true if any condition on timers, phases, or victory uses `TimerTimeRemaining`.
    pub fn needs_timer_snapshot(&self) -> bool {
        let timer_conds = self.timers.iter().flat_map(|t| t.conditions.iter());
        let phase_conds = self.phases.iter().flat_map(|p| p.conditions.iter());
        let victory_conds = self.victory_conditions.iter();

        timer_conds
            .chain(phase_conds)
            .chain(victory_conds)
            .any(|c| c.uses_timer_time_remaining())
    }

    /// Returns the set of timer IDs needed for phase/counter trigger evaluation.
    ///
    /// This computes the transitive closure: starting from timer IDs directly referenced
    /// by phase triggers, counter triggers, and victory triggers, it follows timer chains
    /// (timer_expires/timer_started in timer triggers and cancel_triggers, plus chains_to)
    /// until no new timer IDs are discovered.
    ///
    /// Also includes timer IDs from `TimerTimeRemaining` conditions on phases and counters.
    pub fn phase_relevant_timer_ids(&self) -> std::collections::HashSet<String> {
        use std::collections::HashSet;

        let mut relevant: HashSet<String> = HashSet::new();

        // Seed: collect timer IDs from phase start/end triggers
        for phase in &self.phases {
            phase.start_trigger.collect_timer_refs(&mut relevant);
            if let Some(ref end) = phase.end_trigger {
                end.collect_timer_refs(&mut relevant);
            }
        }

        // Seed: collect timer IDs from counter triggers
        for counter in &self.counters {
            counter.increment_on.collect_timer_refs(&mut relevant);
            if let Some(ref dec) = counter.decrement_on {
                dec.collect_timer_refs(&mut relevant);
            }
            counter.reset_on.collect_timer_refs(&mut relevant);
        }

        // Seed: collect timer IDs from victory trigger
        if let Some(ref vt) = self.victory_trigger {
            vt.collect_timer_refs(&mut relevant);
        }

        // Seed: collect timer IDs from TimerTimeRemaining conditions
        for phase in &self.phases {
            for cond in &phase.conditions {
                Self::collect_condition_timer_refs(cond, &mut relevant);
            }
        }
        for counter_cond in self.victory_conditions.iter() {
            Self::collect_condition_timer_refs(counter_cond, &mut relevant);
        }

        // Transitive closure: follow timer trigger/cancel/chain references,
        // and timer conditions (e.g. TimerTimeRemaining guards on another
        // timer's active state — that timer must also be loaded or its
        // condition will always fail in the parse worker).
        let mut prev_size = 0;
        while relevant.len() != prev_size {
            prev_size = relevant.len();
            let mut new_refs: HashSet<String> = HashSet::new();

            for timer in &self.timers {
                if relevant.contains(&timer.id) {
                    timer.trigger.collect_timer_refs(&mut new_refs);
                    if let Some(ref cancel) = timer.cancel_trigger {
                        cancel.collect_timer_refs(&mut new_refs);
                    }
                    if let Some(ref chain) = timer.chains_to {
                        new_refs.insert(chain.clone());
                    }
                    for cond in &timer.conditions {
                        Self::collect_condition_timer_refs(cond, &mut new_refs);
                    }
                }
            }

            relevant.extend(new_refs);
        }

        relevant
    }

    /// Timers with `wait_for_ability` wired to other timers or to encounter state. Must be empty:
    /// their end moves with the model, so they run on game events only (casts, effects, phases, HP)
    /// and nothing may hang off them
    pub fn dynamic_timer_conflicts(&self) -> Vec<&str> {
        if self.timers.iter().all(|t| t.wait_for_ability.is_empty()) {
            return Vec::new();
        }
        let timer_refs = |t: &BossTimerDefinition| {
            let mut refs = std::collections::HashSet::new();
            t.trigger.collect_timer_refs(&mut refs);
            if let Some(cancel) = &t.cancel_trigger {
                cancel.collect_timer_refs(&mut refs);
            }
            refs.extend(t.chains_to.iter().cloned());
            for cond in &t.conditions {
                Self::collect_condition_timer_refs(cond, &mut refs);
            }
            refs
        };
        // every timer some other timer starts, ends, chains to or checks
        let mut referenced = self.phase_relevant_timer_ids();
        for t in &self.timers {
            referenced.extend(timer_refs(t).into_iter().filter(|id| *id != t.id));
        }
        self.timers
            .iter()
            .filter(|t| !t.wait_for_ability.is_empty() && (referenced.contains(&t.id) || !timer_refs(t).is_empty()))
            .map(|t| t.id.as_str())
            .collect()
    }

    /// Extract timer IDs from TimerTimeRemaining conditions (recursive).
    fn collect_condition_timer_refs(cond: &Condition, out: &mut std::collections::HashSet<String>) {
        match cond {
            Condition::TimerTimeRemaining { timer_id, .. } => {
                out.insert(timer_id.clone());
            }
            Condition::AllOf { conditions } | Condition::AnyOf { conditions } => {
                for c in conditions {
                    Self::collect_condition_timer_refs(c, out);
                }
            }
            Condition::Not { condition } => {
                Self::collect_condition_timer_refs(condition, out);
            }
            _ => {}
        }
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
            .join("definitions/encounters/operations")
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
