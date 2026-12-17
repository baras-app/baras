//! Timer definitions embedded in boss encounters

use serde::{Deserialize, Serialize};

use crate::{AlertTrigger, AudioConfig, Condition, CounterCondition, TimerDisplayTarget, Trigger};

/// Timer definition embedded in boss configs.
///
/// Core turns it into its runtime `TimerDefinition`, filling in the area and
/// boss from the parent encounter.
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
    pub trigger: Trigger,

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
    pub cancel_trigger: Option<Trigger>,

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
        default = "TimerDisplayTarget::default_list",
        alias = "display_target",
        deserialize_with = "crate::deserialize_display_targets"
    )]
    pub display_targets: Vec<TimerDisplayTarget>,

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
