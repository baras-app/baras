use serde::{Deserialize, Deserializer, Serialize};

use crate::{Condition, EffectSelector, Trigger};

// ═══════════════════════════════════════════════════════════════════════════
// Entity Definition (NPCs in the encounter)
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HpMarker {
    /// 0.0-100.0
    pub hp_percent: f32,
    pub label: String,
    /// Empty = all
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<crate::schema::Difficulty>"))]
    pub difficulties: Vec<String>,
    /// None = all sizes
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(with = "Option<crate::schema::GroupSize>"))]
    pub group_size: Option<u8>,
    /// All must hold; empty = always shown
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<Condition>,
}

/// First match wins; an omitted field means "any"
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ShieldHpEntry {
    /// Supports compound keys like "veteran_8". Empty = all
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<crate::schema::Difficulty>"))]
    pub difficulties: Vec<String>,

    /// None = all sizes
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(with = "Option<crate::schema::GroupSize>"))]
    pub group_size: Option<u8>,
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ShieldDefinition {
    pub label: String,
    pub start_trigger: Trigger,
    pub end_trigger: Trigger,

    /// Fallback when no `hp` entry matches
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_i64")]
    pub total: i64,

    /// First match wins; falls back to `total`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hp: Vec<ShieldHpEntry>,

    /// Falls back to the first effect ID in `start_trigger`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_ability_id: Option<u64>,
}

impl ShieldDefinition {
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EntityDefinition {
    pub name: String,

    /// All difficulty variants: SM8, HM8, SM16, HM16/NiM
    #[serde(default)]
    pub ids: Vec<i64>,
    #[serde(default)]
    pub is_boss: bool,

    /// Defaults to `is_boss`; true with `is_boss = false` loads the encounter without a health bar
    #[serde(default)]
    pub triggers_encounter: Option<bool>,

    /// In a `_custom` file, absent takes the bundled entity's value
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_kill_target: Option<bool>,

    /// Defaults to `is_boss`. Hides invincible boss phases or shows important adds
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_on_hp_overlay: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hp_markers: Vec<HpMarker>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "deserialize_shields_lossy"
    )]
    pub shields: Vec<ShieldDefinition>,

    /// HP % at which the entity leaves the fight without dying; its bar is removed at or below it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pushes_at: Option<f32>,

    /// False: once pushed during the pull, it stays off the Boss HP overlay
    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub can_return: bool,

    /// A second live instance mid-pull means the boss reset (Zorn & Toth pulled from outside the arena); splits the
    /// encounter
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub single_instance: bool,
}

/// Bad entries are skipped so a shield format change doesn't fail the whole file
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
    pub fn stays_pushed(&self, lowest_hp_pct: f32) -> bool {
        !self.can_return && self.pushes_at.is_some_and(|t| lowest_hp_pct <= t)
    }

    pub fn triggers_encounter(&self) -> bool {
        self.triggers_encounter.unwrap_or(self.is_boss)
    }

    pub fn is_kill_target(&self) -> bool {
        self.is_kill_target.unwrap_or(false)
    }

    pub fn shows_on_hp_overlay(&self) -> bool {
        self.show_on_hp_overlay.unwrap_or(self.is_boss)
    }
}
