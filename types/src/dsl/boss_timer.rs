use serde::{Deserialize, Serialize};

use crate::{AlertTrigger, AudioConfig, Condition, CounterCondition, TimerDisplayTarget, Trigger};

/// Core fills in the area and boss from the parent encounter for its runtime `TimerDefinition`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BossTimerDefinition {
    /// Auto-generated from name if empty
    pub id: String,

    /// Must be unique within the encounter
    pub name: String,

    /// Defaults to name
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_text: Option<String>,

    /// Editor only; never read at runtime
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub trigger: Trigger,

    /// 0 = instant, use with is_alert
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_f32")]
    pub duration_secs: f32,
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub is_alert: bool,
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_alert_trigger_none")]
    pub alert_on: AlertTrigger,

    /// None = timer name
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_text: Option<String>,

    /// Seconds (0..10) of live alert when `alert_on == Countdown`; None disables Countdown
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_countdown_secs: Option<f32>,

    /// [R, G, B, A]
    #[serde(
        default = "crate::serde_defaults::default_timer_color",
        skip_serializing_if = "crate::serde_defaults::is_default_timer_color"
    )]
    pub color: [u8; 4],

    /// Not auto-filled from the trigger: the trigger ability often differs from the one the timer represents
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_ability_id: Option<u64>,

    /// AND'd. Legacy `phases` and `counter_condition` are merged into these at runtime
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<Condition>,

    /// DEPRECATED: use `conditions` with `phase_active`
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_empty_vec")]
    pub phases: Vec<String>,

    /// DEPRECATED: use `conditions` with `counter_compare`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_condition: Option<CounterCondition>,
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_empty_vec")]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<crate::schema::Difficulty>"))]
    pub difficulties: Vec<String>,

    /// None = all sizes
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(with = "Option<crate::schema::GroupSize>"))]
    pub group_size: Option<u8>,
    #[serde(
        default = "crate::serde_defaults::default_true",
        skip_serializing_if = "crate::serde_defaults::is_true"
    )]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub can_be_refreshed: bool,

    /// Ignore this timer's own trigger for this many seconds after it last fired (alerts included)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrigger_lockout_secs: Option<f32>,

    /// 0 = no repeat
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_u8")]
    pub repeats: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chains_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancel_trigger: Option<Trigger>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_at_secs: Option<f32>,
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub show_on_raid_frames: bool,

    /// 0 = always show
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_zero_f32")]
    pub show_at_secs: f32,

    /// Missing defaults to `[TimersA]` (pre-multi-target behavior); `"none"`/`[]` is an empty Vec. Always serialized so
    /// an explicit empty Vec isn't re-defaulted
    #[serde(
        default = "TimerDisplayTarget::default_list",
        alias = "display_target",
        deserialize_with = "crate::deserialize_display_targets"
    )]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "crate::schema::OneOrMany<crate::TimerDisplayTarget>")
    )]
    pub display_targets: Vec<TimerDisplayTarget>,

    // ─── Audio ───────────────────────────────────────────────────────────────
    #[serde(default, skip_serializing_if = "AudioConfig::is_default")]
    pub audio: AudioConfig,

    // ─── Advanced ────────────────────────────────────────────────────────────
    /// Boss timers default to one instance regardless of target
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub per_target: bool,

    /// Separate instance per caster; wins over `per_target`. Canceled when that caster dies
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub per_source: bool,

    /// Populated from preferences, not saved to TOML
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<crate::schema::RoleName>"))]
    pub roles: Vec<String>,

    /// Display only: a model-driven timer may not drive phases, counters or conditions
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wait_for_ability: Vec<u64>,

    /// A near tie never moves the bar earlier, only later
    #[serde(default, skip_serializing_if = "crate::serde_defaults::is_false")]
    pub hold_on_near_tie: bool,

    /// Width of the outlined "could land now" zone before the bar's zero, in boss GCDs (1.5s).
    /// Model-driven bars default to 1; a fixed timer draws one only when this is set
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_gcds: Option<f32>,

    /// Moves these running timers' end to now + duration instead of showing its own bar; they keep their fill
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves_timer: Vec<String>,
}
