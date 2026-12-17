//! NPC entities of a boss encounter: roster entries, HP markers and shields

use serde::{Deserialize, Deserializer, Serialize};

use crate::{Condition, EffectSelector, Trigger};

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
}

/// Definition of an NPC entity in the encounter (boss or add).
/// Entities are defined once and referenced by name in triggers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
/// are skipped rather than failing the entire file.
/// This provides forward/backward compatibility when the shield format changes.
fn deserialize_shields_lossy<'de, D>(deserializer: D) -> Result<Vec<ShieldDefinition>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw: Vec<serde_json::Value> = Vec::deserialize(deserializer)?;
    Ok(raw
        .into_iter()
        .filter_map(|value| ShieldDefinition::deserialize(value).ok())
        .collect())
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
