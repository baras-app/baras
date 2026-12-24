use serde::{Deserialize, Serialize};

use crate::dsl::AudioConfig;
use crate::dsl::{DslError, Trigger, first_version, newer_version};
use crate::game_data::{Discipline, DisciplineFilter};

pub use crate::dsl::EntityFilter;
pub use crate::dsl::{AbilitySelector, EffectSelector};
pub use baras_types::{AlertTrigger, DisplayTarget, RefreshAbility, RefreshScope, RefreshTrigger};

// ═══════════════════════════════════════════════════════════════════════════
// Effect Definitions
// ═══════════════════════════════════════════════════════════════════════════

const DEFAULT_EFFECT_COLOR: [u8; 4] = [128, 128, 128, 255];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectDefinition {
    pub id: String,

    pub name: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_text: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,

    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub enabled: bool,

    // ─── Trigger ────────────────────────────────────────────────────────────
    pub trigger: Trigger,

    /// Only expire via duration_secs (cooldowns that shouldn't end when the buff is consumed).
    /// Cooldowns (DisplayTarget::Cooldowns) always ignore effect removed events.
    #[serde(
        default,
        alias = "fixed_duration",
        skip_serializing_if = "crate::serde_defaults::is_false"
    )]
    pub ignore_effect_removed: bool,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refresh_abilities: Vec<RefreshAbility>,

    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_aoe_refresh: bool,

    /// Any damage from the ability after activation refreshes the target. Default (false) is strict DOT mode:
    /// anchor on the primary target, then collect hits within ±10ms so dot ticks don't false-refresh.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub aoe_refresh_immediate: bool,

    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_refreshed_on_modify: bool,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_charges: Option<u8>,

    /// Game keeps at most one instance per target across all sources (e.g. Kolto Shell, Trauma Probe); any
    /// caster's reapply refreshes the original caster's instance, which retains credit.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub single_instance_per_target: bool,

    // ─── Duration ───────────────────────────────────────────────────────────
    /// None = indefinite/unknown
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<f32>,

    /// duration = base_duration / (1 + alacrity_percent/100)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_affected_by_alacrity: bool,

    /// Seconds of light-blue "ready" state after the cooldown expires (0 = disabled)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_f32")]
    pub cooldown_ready_secs: f32,

    // ─── Display ────────────────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 4]>,

    /// Only show when remaining time is at or below this threshold (0 = always show)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_f32")]
    pub show_at_secs: f32,

    #[serde(
        default,
        alias = "display_target",
        deserialize_with = "baras_types::deserialize_display_targets",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub display_targets: Vec<DisplayTarget>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_ability_id: Option<u64>,

    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub show_icon: bool,

    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub display_source: bool,

    /// Suppressed when the target is the source. Not `display_target`: that is a legacy alias of `display_targets`.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub show_target: bool,

    /// Pin the icon whenever the local discipline matches, desaturated while inactive (e.g. tank guard).
    /// Nothing shows before discipline detection.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub track_uptime: bool,

    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub track_uptime_after_first: bool,

    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub stack_priority: bool,

    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub show_countdown: bool,

    /// Floored at 1, so a non-stacking instance shows "1"; Effects A/B/C and raid frames (which hide counts below 2).
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub show_single_stack: bool,

    // ─── Discipline Scoping ────────────────────────────────────────────────
    /// Local player's discipline; empty = all. Does not affect NPCs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disciplines: Vec<Discipline>,

    /// Empty = no constraint. When set, NPCs, companions and players of unknown discipline never match.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_disciplines: Vec<DisciplineFilter>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub target_disciplines: Vec<DisciplineFilter>,

    // ─── Behavior ───────────────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub ignore_refreshes: bool,

    /// Which axis of (source, target) identifies "the same instance": `Source` collapses targets, `Target` sources.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_default_refresh_scope")]
    pub refresh_scope: RefreshScope,

    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub persist_past_death: bool,

    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub track_outside_combat: bool,

    // ─── Timer Integration ──────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_apply_trigger_timer: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_expire_trigger_timer: Option<String>,

    // ─── Alerts ────────────────────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_alert: bool,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_text: Option<String>,

    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_alert_trigger_none")]
    pub alert_on: AlertTrigger,

    /// With `alert_on == Countdown`: trailing window in seconds (0..10) the live alert shows
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_countdown_secs: Option<f32>,

    // ─── Audio ─────────────────────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "AudioConfig::is_default")]
    pub audio: AudioConfig,

    // ─── Modifiers ────────────────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modifiers: Vec<baras_types::EffectModifier>,
}

impl EffectDefinition {
    pub fn effective_color(&self) -> [u8; 4] {
        self.color.unwrap_or(DEFAULT_EFFECT_COLOR)
    }

    pub fn displays_on(&self, target: DisplayTarget) -> bool {
        self.display_targets.contains(&target)
    }

    pub fn display_text(&self) -> &str {
        self.display_text.as_deref().unwrap_or(&self.name)
    }

    pub(crate) fn is_effect_applied_trigger(&self) -> bool {
        matches!(self.trigger, Trigger::EffectApplied { .. })
    }

    pub(crate) fn is_effect_removed_trigger(&self) -> bool {
        matches!(self.trigger, Trigger::EffectRemoved { .. })
    }

    pub(crate) fn is_ability_cast_trigger(&self) -> bool {
        matches!(self.trigger, Trigger::AbilityCast { .. })
    }

    pub(crate) fn is_damage_taken_trigger(&self) -> bool {
        matches!(self.trigger, Trigger::DamageTaken { .. })
    }

    pub(crate) fn is_healing_taken_trigger(&self) -> bool {
        matches!(self.trigger, Trigger::HealingTaken { .. })
    }

    pub(crate) fn find_refresh_ability(&self, ability_id: u64, ability_name: Option<&str>) -> Option<&RefreshAbility> {
        self.refresh_abilities
            .iter()
            .find(|r| r.matches(ability_id, ability_name))
    }

    /// Empty list or unknown discipline (not yet detected) matches, so effects aren't hidden early.
    pub fn matches_discipline(&self, discipline: Option<&Discipline>) -> bool {
        if self.disciplines.is_empty() {
            return true;
        }
        discipline.map(|d| self.disciplines.contains(d)).unwrap_or(true)
    }

    pub(crate) fn uptime_icon_id(&self) -> u64 {
        if let Some(id) = self.icon_ability_id {
            return id;
        }
        match &self.trigger {
            Trigger::EffectApplied { effects, .. } | Trigger::EffectRemoved { effects, .. } => {
                effects.iter().find_map(|s| match s {
                    EffectSelector::Id(id) => Some(*id),
                    EffectSelector::Name(_) => None,
                })
            }
            Trigger::AbilityCast { abilities, .. }
            | Trigger::DamageTaken { abilities, .. }
            | Trigger::HealingTaken { abilities, .. } => abilities.iter().find_map(|s| match s {
                AbilitySelector::Id(id) => Some(*id),
                AbilitySelector::Name(_) => None,
            }),
            _ => None,
        }
        .unwrap_or(0)
    }

    pub fn source_filter(&self) -> &EntityFilter {
        match &self.trigger {
            Trigger::EffectApplied { source, .. }
            | Trigger::EffectRemoved { source, .. }
            | Trigger::AbilityCast { source, .. }
            | Trigger::DamageTaken { source, .. }
            | Trigger::HealingTaken { source, .. } => source,
            _ => &EntityFilter::Any,
        }
    }

    pub fn target_filter(&self) -> &EntityFilter {
        match &self.trigger {
            Trigger::EffectApplied { target, .. }
            | Trigger::EffectRemoved { target, .. }
            | Trigger::AbilityCast { target, .. }
            | Trigger::DamageTaken { target, .. }
            | Trigger::HealingTaken { target, .. } => target,
            _ => &EntityFilter::Any,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Config File Structure
// ═══════════════════════════════════════════════════════════════════════════

/// Language of effect definitions. Version 2 reads the same as 1: exports have carried it since the user's
/// override file moved to format 2.
pub const EFFECTS_DSL_VERSION: u32 = 2;

pub fn parse_effect_definitions(content: &str) -> Result<DefinitionConfig, DslError> {
    let newer = |version| DslError::Newer {
        version,
        supported: EFFECTS_DSL_VERSION,
    };
    match toml::from_str::<DefinitionConfig>(content) {
        Ok(config) if config.version > EFFECTS_DSL_VERSION => Err(newer(config.version)),
        Ok(config) => Ok(config),
        Err(e) => Err(newer_version(content, EFFECTS_DSL_VERSION).map_or(DslError::Parse(e), newer)),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DefinitionConfig {
    #[serde(default = "first_version")]
    pub version: u32,

    #[serde(default, rename = "effect")]
    pub effects: Vec<EffectDefinition>,
}
