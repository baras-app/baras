use serde::{Deserialize, Serialize};

use crate::{
    AbilitySelector, Condition, Discipline, DisciplineFilter, DisplayTarget, EffectAlert, EffectAudio, EffectContent,
    EffectModifier, EffectSelector, EntityFilter, RefreshAbility, TrackedPer, Trigger,
};

const DEFAULT_EFFECT_COLOR: [u8; 4] = [128, 128, 128, 255];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EffectDefinition {
    pub id: String,

    pub name: String,

    /// The name on the Republic side of a mirror pair; `name` is the Imperial one then
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror_name: Option<String>,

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

    /// All must be true for the trigger to fire
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<Condition>,

    /// Talents and gear one of which gives it. Blocks nothing: the log only has it when one is there. Lists gray it out
    /// while none is picked
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comes_from: Vec<String>,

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

    #[serde(default, alias = "default_charges", skip_serializing_if = "Option::is_none")]
    pub default_stacks: Option<u8>,

    /// Game keeps at most one instance per target across all sources (e.g. Kolto Shell, Trauma Probe); any
    /// caster's reapply refreshes the original caster's instance, which retains credit.
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub single_instance_per_target: bool,

    // ─── Duration ───────────────────────────────────────────────────────────
    /// None = indefinite/unknown
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<f32>,

    /// The player changed a bundled effect's duration: modifiers without a trigger leave it alone
    #[serde(skip)]
    pub is_duration_from_player: bool,

    /// duration = base_duration / (1 + alacrity_percent/100)
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_affected_by_alacrity: bool,

    /// The ability has several charges that come back one after another: the bar is the recharge that runs, the count
    /// the charges left. Stacks are the game's own count of an effect. None = 1
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_charges: Option<u8>,

    /// Seconds it is still drawn as ready once it is up (0 = not)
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
        deserialize_with = "crate::deserialize_display_targets",
        skip_serializing_if = "Vec::is_empty"
    )]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "crate::schema::OneOrMany<crate::DisplayTarget>")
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

    // ─── Scoping ────────────────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "EffectContent::is_all")]
    pub content: EffectContent,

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

    /// Seconds to ignore the trigger after it last fired, for the same instance key
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrigger_lockout_secs: Option<f32>,

    /// What there is one of: one per caster and target, per caster whoever it lands on, or per target whoever cast it
    #[serde(
        default,
        alias = "refresh_scope",
        skip_serializing_if = "crate::serde_defaults::is_default_tracked_per"
    )]
    pub tracked_per: TrackedPer,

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

    /// With `is_alert` all of them fire with the trigger
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alerts: Vec<EffectAlert>,

    #[serde(default, skip_serializing_if = "EffectAudio::is_default")]
    pub audio: EffectAudio,

    // ─── Modifiers ────────────────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modifiers: Vec<EffectModifier>,
}

pub(crate) fn side_name<'a>(name: &'a str, mirror_name: Option<&'a str>, is_republic: bool) -> &'a str {
    mirror_name.filter(|_| is_republic).unwrap_or(name)
}

impl EffectDefinition {
    pub fn effective_color(&self) -> [u8; 4] {
        self.color.unwrap_or(DEFAULT_EFFECT_COLOR)
    }

    pub fn displays_on(&self, target: DisplayTarget) -> bool {
        self.display_targets.contains(&target)
    }

    pub fn name_for(&self, is_republic: bool) -> &str {
        side_name(&self.name, self.mirror_name.as_deref(), is_republic)
    }

    pub fn display_text_for(&self, is_republic: bool) -> &str {
        (self.display_text.as_deref()).unwrap_or_else(|| self.name_for(is_republic))
    }

    pub fn find_refresh_ability(&self, ability_id: u64, ability_name: Option<&str>) -> Option<&RefreshAbility> {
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

    pub fn uptime_icon_id(&self) -> u64 {
        if let Some(id) = self.icon_ability_id {
            return id;
        }
        match self.trigger.first_branch() {
            Trigger::EffectApplied { effects, .. }
            | Trigger::EffectRemoved { effects, .. }
            | Trigger::StacksChanged { effects, .. } => effects.iter().find_map(|s| match s {
                EffectSelector::Id(id) => Some(*id),
                EffectSelector::Name(_) => None,
            }),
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
        self.trigger
            .first_branch()
            .source_filter()
            .unwrap_or(&EntityFilter::Any)
    }

    pub fn target_filter(&self) -> &EntityFilter {
        self.trigger
            .first_branch()
            .target_filter()
            .unwrap_or(&EntityFilter::Any)
    }
}
