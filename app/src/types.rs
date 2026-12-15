//! Frontend type definitions
//!
//! Contains types used by the Dioxus frontend, including re-exports from
//! baras-types and frontend-specific types that mirror backend structures.

use serde::{Deserialize, Deserializer, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Re-exports from baras-types (shared with backend)
// ─────────────────────────────────────────────────────────────────────────────

pub use baras_types::{
    // Selectors (unified ID-or-Name matching)
    AbilityNaming,
    AbilitySelector,
    // Config types
    AlertsOverlayConfig,
    AppConfig,
    BossHealthConfig,
    ChallengeColumns,
    ChallengeLayout,
    ChargeDirection,
    ClassColorConfig,
    ClassIconMode,
    Color,
    CombatLogSessionState,
    CooldownTrackerConfig,
    DataTab,
    DotTrackerConfig,
    EffectFilters,
    EffectModifier,
    EffectScope,
    EffectSelector,
    EffectStackConfig,
    EffectsAConfig,
    EnemyViewsState,
    EntityFilter,
    EntitySelector,
    IconPosition,
    LeadIn,
    MAX_PROFILES,
    MainTab,
    MirrorAbility,
    MitigationType,
    OverlayAppearanceConfig,
    OverlaySettings,
    OverlayStepPatch,
    PersonalOverlayConfig,
    PersonalStat,
    PositionAxis,
    PositionConstraint,
    PositionEntity,
    PositionOp,
    RaidOverlaySettings,
    RefreshAbility,
    RefreshScope,
    RefreshTrigger,
    SortColumn,
    SortDirection,
    SoundCategory,
    StackAggregation,
    TimerOverlayConfig,
    // Trigger type (shared across timers, phases, counters)
    Trigger,
    UiSessionState,
    UsageSortColumn,
    ViewMode,
    WEB_OVERLAY_URL,
};

// Type alias for context-specific trigger usage
pub type TimerTrigger = Trigger;

// ─────────────────────────────────────────────────────────────────────────────
// Frontend-Only Types (mirror backend structures)
// ─────────────────────────────────────────────────────────────────────────────

/// Session information from the backend
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInfo {
    pub player_name: Option<String>,
    pub player_class: Option<String>,
    pub player_discipline: Option<String>,
    /// Discipline icon filename (e.g., "medicine.png")
    #[serde(default)]
    pub class_icon: Option<String>,
    /// Role icon filename (e.g., "icon_heal.png")
    #[serde(default)]
    pub role_icon: Option<String>,
    pub area_name: Option<String>,
    pub in_combat: bool,
    pub encounter_count: usize,
    /// Session start, `%Y-%m-%dT%H:%M:%S` local time (see `display::date_clock`)
    pub session_start: Option<String>,
    /// Session end for historical sessions, same format
    pub session_end: Option<String>,
    /// Duration formatted as short form (e.g., "47m" or "1h 23m") — always computed
    pub duration_formatted: Option<String>,
    /// True if the log file's last event is older than 30 minutes (no active session)
    #[serde(default)]
    pub stale_session: bool,
    /// True if this log file contains events from multiple characters (corrupted)
    #[serde(default)]
    pub character_mismatch: bool,
    /// True if the log file started without an AreaEntered event
    #[serde(default)]
    pub missing_area: bool,
    /// `missing_area`, and engaging an NPC can still restore the session
    #[serde(default)]
    pub area_resume_pending: bool,
}

/// Overlay status response from backend
#[derive(Debug, Clone, Default, Deserialize)]
pub struct OverlayStatus {
    /// Config keys of every enabled overlay
    pub enabled: std::collections::HashSet<String>,
    pub overlays_visible: bool,
    pub move_mode: bool,
    pub rearrange_mode: bool,
    /// Whether overlays are currently suppressed by any auto-hide condition
    #[serde(default)]
    pub auto_hidden: bool,
    /// Config keys of running overlays found off screen when shown
    #[serde(default)]
    pub offscreen: Vec<String>,
}

/// Area visit info for display in file browser
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AreaVisitInfo {
    /// Display string: "AreaName Difficulty" (e.g., "Dxun NiM 8")
    pub display: String,
    /// Raw area name
    pub area_name: String,
    /// Difficulty string (may be empty)
    pub difficulty: String,
    /// Badge tier from the area and difficulty IDs
    /// ("arena"/"warzone"/"fp"/"nim"/"hm"/"sm"), language-independent
    #[serde(default)]
    pub difficulty_tier: Option<String>,
}

/// Log file metadata for file browser
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LogFileInfo {
    pub path: String,
    pub display_name: String,
    pub character_name: Option<String>,
    pub date: String,
    /// Day of week (e.g., "Sunday")
    #[serde(default)]
    pub day_of_week: String,
    pub is_empty: bool,
    pub file_size: u64,
    /// Areas/operations visited in this file (None if not yet indexed)
    pub areas: Option<Vec<AreaVisitInfo>>,
    /// Saved Parsely link from a previous upload
    #[serde(default)]
    pub parsely: Option<String>,
    #[serde(default)]
    pub link: baras_types::history::LogLink,
}

/// Update availability info from backend
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

/// Changelog response from backend
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChangelogResponse {
    #[serde(default)]
    pub first_run: bool,
    pub should_show: bool,
    pub html: Option<String>,
    pub version: String,
}

// ─────────────────────────────────────────────────────────────────────────────
// Metric Types
// ─────────────────────────────────────────────────────────────────────────────

/// Available metric overlay types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MetricType {
    Dps,
    EDps,
    BossDps,
    Hps,
    EHps,
    #[serde(rename = "abs", alias = "htps")]
    Htps,
    Dtps,
    Tps,
    Apm,
    Interrupts,
    /// Serialized form must match `config_key()` — the frontend compares
    /// status lists against config keys
    #[serde(rename = "incoming_damage")]
    IncomingDamage,
}

impl MetricType {
    /// Human-readable label for display
    pub fn label(&self) -> &'static str {
        match self {
            MetricType::Dps => "Damage",
            MetricType::EDps => "Damage (Raw/Boss)",
            MetricType::BossDps => "Boss Damage",
            MetricType::Hps => "Healing",
            MetricType::EHps => "Effective Healing",
            MetricType::Tps => "Threat",
            MetricType::Dtps => "Damage Taken",
            MetricType::Htps => "Healing Taken",
            MetricType::Apm => "APM",
            MetricType::Interrupts => "Interrupts",
            MetricType::IncomingDamage => "Incoming Damage",
        }
    }

    /// What the bar measures and, for split bars, what each shade is
    /// (`extract_values` in the backend's `overlay/metrics.rs`)
    pub fn tooltip(&self) -> &'static str {
        match self {
            MetricType::Dps => "All damage dealt",
            MetricType::EDps => "All damage dealt. Solid: damage to bosses. Lighter: damage to everything else",
            MetricType::BossDps => "Damage dealt to bosses only",
            MetricType::Hps => "All healing done. Solid: effective healing. Lighter: overheal",
            MetricType::EHps => "Effective healing done. Solid: healing. Blue: shielding",
            MetricType::Tps => "Threat generated",
            MetricType::Dtps => "Damage taken after mitigation",
            MetricType::Htps => "All healing received. Solid: effective healing. Lighter: overheal",
            MetricType::Apm => "Actions per minute",
            MetricType::Interrupts => "Interrupt casts",
            MetricType::IncomingDamage => "Who is hitting you over the past 20 seconds",
        }
    }

    /// Font Awesome icon class for overlay button display
    pub fn icon_class(&self) -> &'static str {
        match self {
            MetricType::Dps => "fa-solid fa-khanda",
            MetricType::EDps => "fa-solid fa-crosshairs",
            MetricType::BossDps => "fa-solid fa-skull",
            MetricType::Hps => "fa-solid fa-heart",
            MetricType::EHps => "fa-solid fa-hand-holding-heart",
            MetricType::Htps => "fa-solid fa-kit-medical",
            MetricType::Dtps => "fa-solid fa-shield",
            MetricType::Tps => "fa-solid fa-triangle-exclamation",
            MetricType::Apm => "fa-solid fa-gauge-high",
            MetricType::Interrupts => "fa-solid fa-hand",
            MetricType::IncomingDamage => "fa-solid fa-burst",
        }
    }

    /// Config key used for persistence
    pub fn config_key(&self) -> &'static str {
        match self {
            MetricType::Dps => "dps",
            MetricType::EDps => "edps",
            MetricType::BossDps => "bossdps",
            MetricType::Hps => "hps",
            MetricType::EHps => "ehps",
            MetricType::Tps => "tps",
            MetricType::Dtps => "dtps",
            MetricType::Htps => "abs",
            MetricType::Apm => "apm",
            MetricType::Interrupts => "interrupts",
            MetricType::IncomingDamage => "incoming_damage",
        }
    }

    /// All metric overlay types (for iteration)
    pub fn all() -> &'static [MetricType] {
        &[
            MetricType::Dps,
            MetricType::EDps,
            MetricType::BossDps,
            MetricType::Hps,
            MetricType::EHps,
            MetricType::Htps,
            MetricType::Dtps,
            MetricType::Tps,
            MetricType::Apm,
            MetricType::Interrupts,
            MetricType::IncomingDamage,
        ]
    }

    /// Metric types shown in the "PvP" overlay controls column
    /// (everything else goes in the "Metrics" column)
    pub fn pvp() -> &'static [MetricType] {
        &[MetricType::IncomingDamage]
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Type Enum
// ─────────────────────────────────────────────────────────────────────────────

/// Unified overlay kind - matches backend OverlayType
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(tag = "type", content = "value")]
pub enum OverlayType {
    Metric(MetricType),
    Personal,
    Raid,
    BossHealth,
    TimersA,
    TimersB,
    Challenges,
    Alerts,
    EffectsA,
    EffectsB,
    EffectsC,
    Cooldowns,
    CooldownsB,
    DotTracker,
    Notes,
    CombatTime,
    OperationTimer,
    EnemyFrames,
    AbilityCast,
    PvpScorecard,
    BossPriority,
}

// ─────────────────────────────────────────────────────────────────────────────
// Audio Configuration (shared across timers, effects, alerts)
// ─────────────────────────────────────────────────────────────────────────────

/// Audio configuration shared by timers, effects, and alerts
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AudioConfig {
    /// Master toggle for audio on this item
    #[serde(default)]
    pub enabled: bool,

    /// Audio file to play (relative to sounds directory)
    #[serde(default)]
    pub file: Option<String>,

    /// Seconds before expiration to play audio (0 = on expiration)
    #[serde(default)]
    pub offset: u8,

    /// Start countdown audio at N seconds remaining (0 = disabled)
    #[serde(default)]
    pub countdown_start: u8,

    /// Voice pack for countdown (None = default)
    #[serde(default)]
    pub countdown_voice: Option<String>,

    /// Alert overlay text; not editable here, carried so a save keeps it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_text: Option<String>,
}

// ─────────────────────────────────────────────────────────────────────────────
// DSL Types (mirror backend for direct use)
// ─────────────────────────────────────────────────────────────────────────────

/// Boss definition with file path context (mirrors baras_core::boss::BossWithPath)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BossWithPath {
    pub boss: BossEncounterDefinition,
    pub file_path: String,
    pub category: String,
    #[serde(default)]
    pub is_builtin: bool,
    /// Timer IDs from the bundled definition that are unmodified.
    #[serde(default)]
    pub builtin_timer_ids: Vec<String>,
    /// Timer IDs from the bundled definition the user edited structurally (pinned to their copy)
    #[serde(default)]
    pub modified_timer_ids: Vec<String>,
    /// Per timer ID: the cosmetic fields the player set as preferences
    #[serde(default)]
    pub timer_pref_fields: std::collections::HashMap<String, Vec<String>>,
    /// Phase IDs from the bundled definition that are unmodified.
    #[serde(default)]
    pub builtin_phase_ids: Vec<String>,
    /// Phase IDs from the bundled definition that the user has modified.
    #[serde(default)]
    pub modified_phase_ids: Vec<String>,
    /// Counter IDs from the bundled definition that are unmodified.
    #[serde(default)]
    pub builtin_counter_ids: Vec<String>,
    /// Counter IDs from the bundled definition that the user has modified.
    #[serde(default)]
    pub modified_counter_ids: Vec<String>,
    /// Challenge IDs from the bundled definition that are unmodified.
    #[serde(default)]
    pub builtin_challenge_ids: Vec<String>,
    /// Challenge IDs from the bundled definition that the user has modified.
    #[serde(default)]
    pub modified_challenge_ids: Vec<String>,
}

/// Full boss encounter definition (mirrors baras_core::dsl::BossEncounterDefinition)
/// NOTE: Uses snake_case to match core type serialization (no camelCase transform)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BossEncounterDefinition {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// Whether this boss definition is enabled.
    /// Disabled bosses are skipped for encounter detection and timer loading.
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub area_name: String,
    #[serde(default)]
    pub area_id: i64,
    #[serde(default)]
    pub difficulties: Vec<String>,
    #[serde(default)]
    pub entities: Vec<EntityDefinition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<baras_types::MapDefinition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub map_pages: Vec<String>,
    #[serde(default)]
    pub phases: Vec<PhaseDefinition>,
    #[serde(default)]
    pub counters: Vec<CounterDefinition>,
    #[serde(default, rename = "timer")]
    pub timers: Vec<BossTimerDefinition>,
    #[serde(default)]
    pub challenges: Vec<ChallengeDefinition>,
    /// User notes for this encounter (Markdown formatted)
    #[serde(default)]
    pub notes: Option<String>,
    /// Whether this is the final boss of an operation (auto-stops ops timer on kill)
    #[serde(default)]
    pub is_final_boss: bool,
}

fn default_enabled() -> bool {
    true
}

/// Which overlay should display this timer
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerDisplayTarget {
    /// Show on Timers A overlay (default for backward compatibility)
    #[default]
    TimersA,
    /// Show on Timers B overlay
    TimersB,
    /// No overlay display (alerts only); also what the removed `ability_queue` target loads as
    #[serde(alias = "ability_queue")]
    None,
}

impl TimerDisplayTarget {
    pub fn label(&self) -> &'static str {
        match self {
            Self::TimersA => "Timers A",
            Self::TimersB => "Timers B",
            Self::None => "None",
        }
    }

    pub fn all() -> &'static [TimerDisplayTarget] {
        &[Self::TimersA, Self::TimersB, Self::None]
    }
}

/// Default for `display_targets` when the field is missing entirely from
/// an incoming payload. Returns `[TimersA]` to mirror the pre-rename behavior
/// (the old singular `display_target` defaulted to `TimersA`).
fn default_timer_display_targets() -> Vec<TimerDisplayTarget> {
    vec![TimerDisplayTarget::TimersA]
}

/// Deserialize `display_targets` accepting either a single bare value
/// (legacy `display_target = "timers_a"`) or an array
/// (`display_targets = ["timers_a", "timers_b"]`).
/// `None` values are filtered out so explicit `"none"` / `[]` = no overlay display.
fn deserialize_timer_display_targets<'de, D>(deserializer: D) -> Result<Vec<TimerDisplayTarget>, D::Error>
where
    D: Deserializer<'de>,
{
    use serde::de::{self, SeqAccess, Visitor};
    use std::fmt;

    struct OneOrMany;

    impl<'de> Visitor<'de> for OneOrMany {
        type Value = Vec<TimerDisplayTarget>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a timer display target string or a list of them")
        }

        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            let t = TimerDisplayTarget::deserialize(de::value::StrDeserializer::<E>::new(v))?;
            Ok(if matches!(t, TimerDisplayTarget::None) {
                Vec::new()
            } else {
                vec![t]
            })
        }

        fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
            self.visit_str(&v)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while let Some(item) = seq.next_element::<TimerDisplayTarget>()? {
                if !matches!(item, TimerDisplayTarget::None) && !out.contains(&item) {
                    out.push(item);
                }
            }
            Ok(out)
        }
    }

    deserializer.deserialize_any(OneOrMany)
}

/// Timer definition (mirrors baras_core::dsl::BossTimerDefinition)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossTimerDefinition {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub display_text: Option<String>,
    /// Free-text note, shown in the editor only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub trigger: Trigger,
    #[serde(default)]
    pub duration_secs: f32,
    #[serde(default)]
    pub is_alert: bool,
    #[serde(default)]
    pub alert_on: AlertTrigger,
    #[serde(default)]
    pub alert_text: Option<String>,
    /// When `alert_on == Countdown`, the trailing window (in seconds, 0..10)
    /// during which the live-updating alert is shown.
    #[serde(default)]
    pub alert_countdown_secs: Option<f32>,
    #[serde(default = "default_timer_color")]
    pub color: [u8; 4],
    #[serde(default)]
    pub icon_ability_id: Option<u64>,
    #[serde(default)]
    pub conditions: Vec<Condition>,
    #[serde(default)]
    pub phases: Vec<String>,
    #[serde(default)]
    pub counter_condition: Option<CounterCondition>,
    #[serde(default)]
    pub difficulties: Vec<String>,
    #[serde(default)]
    pub group_size: Option<u8>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub can_be_refreshed: bool,
    #[serde(default)]
    pub per_target: bool,
    #[serde(default)]
    pub per_source: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrigger_lockout_secs: Option<f32>,
    #[serde(default)]
    pub repeats: u8,
    #[serde(default)]
    pub chains_to: Option<String>,
    #[serde(default)]
    pub cancel_trigger: Option<Trigger>,
    #[serde(default)]
    pub alert_at_secs: Option<f32>,
    #[serde(default)]
    pub show_on_raid_frames: bool,
    #[serde(default)]
    pub show_at_secs: f32,
    /// Which overlays should display this timer. Backwards-compatible with
    /// the legacy `display_target = "..."` single-value form via a custom
    /// deserializer; `"none"` / `[]` deserializes to an empty Vec, while a
    /// missing field defaults to `[TimersA]` to match pre-rename behavior.
    ///
    /// Always serialized (no `skip_serializing_if`) so the IPC payload
    /// preserves an empty Vec — otherwise the backend's `default` re-fills
    /// it with `[TimersA]` and the user's "no overlay" choice is lost.
    #[serde(
        default = "default_timer_display_targets",
        alias = "display_target",
        deserialize_with = "deserialize_timer_display_targets"
    )]
    pub display_targets: Vec<TimerDisplayTarget>,
    #[serde(default)]
    pub audio: AudioConfig,
    /// Role filter: which roles should see this timer (empty vec = hidden for all roles)
    #[serde(default)]
    pub roles: Vec<String>,
    /// Ability ids whose predicted cast the timer's zero follows (no editor control yet; kept on save)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wait_for_ability: Vec<u64>,
    /// A near tie never moves the model-driven bar earlier (no editor control yet; kept on save)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hold_on_near_tie: bool,
    /// Outlined zone before the bar's zero, in boss GCDs (no editor control yet; kept on save)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_gcds: Option<f32>,
    /// Running timers whose end this one moves instead of showing a bar (no editor control yet; kept on save)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves_timer: Vec<String>,
}

fn default_timer_color() -> [u8; 4] {
    [255, 128, 0, 255]
}

/// Phase definition (mirrors baras_core::dsl::PhaseDefinition)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhaseDefinition {
    pub id: String,
    pub name: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub display_text: Option<String>,
    /// Free-text note, shown in the editor only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(alias = "trigger")]
    pub start_trigger: Trigger,
    #[serde(default)]
    pub end_trigger: Option<Trigger>,
    #[serde(default)]
    pub preceded_by: Option<String>,
    #[serde(default)]
    pub conditions: Vec<Condition>,
    #[serde(default)]
    pub counter_condition: Option<CounterCondition>,
    #[serde(default)]
    pub resets_counters: Vec<String>,
    /// Difficulty tiers this phase applies to. Empty = all difficulties.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub difficulties: Vec<String>,
}

/// Counter definition (mirrors baras_core::dsl::CounterDefinition)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CounterDefinition {
    pub id: String,
    pub name: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub display_text: Option<String>,
    /// Free-text note, shown in the editor only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub increment_on: Trigger,
    #[serde(default)]
    pub decrement_on: Option<Trigger>,
    #[serde(default = "default_reset_trigger")]
    pub reset_on: Trigger,
    #[serde(default)]
    pub initial_value: u32,
    #[serde(default)]
    pub decrement: bool,
    #[serde(default)]
    pub set_value: Option<u32>,
    /// If set, this counter automatically tracks effect stacks instead
    /// of using increment_on/decrement_on triggers.
    #[serde(default)]
    pub track_effect_stacks: Option<EffectStackConfig>,
}

fn default_reset_trigger() -> Trigger {
    Trigger::CombatEnd
}

/// Challenge definition (mirrors baras_core::dsl::ChallengeDefinition)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChallengeDefinition {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub display_text: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    pub metric: ChallengeMetric,
    #[serde(default)]
    pub conditions: Vec<ChallengeCondition>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub color: Option<[u8; 4]>,
    #[serde(default)]
    pub columns: ChallengeColumns,
    /// Difficulty tiers this challenge applies to. Empty = all difficulties.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub difficulties: Vec<String>,
    #[serde(default)]
    pub per_occurrence: bool,
    #[serde(default = "crate::utils::default_true")]
    pub personal_best: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsely: Option<String>,
}

/// HP threshold marker for visual display on boss health bar
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HpMarker {
    pub hp_percent: f32,
    pub label: String,
    /// Difficulty tiers this marker applies to. Empty = all difficulties.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub difficulties: Vec<String>,
    /// Group size this marker applies to (None = all sizes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_size: Option<u8>,
    /// Encounter state conditions that must ALL be true for this marker to appear.
    /// Empty = always shown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<Condition>,
}

/// Per-difficulty HP entry for a shield (mirrors baras_core::dsl::ShieldHpEntry)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShieldHpEntry {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub difficulties: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_size: Option<u8>,
    pub total: i64,
}

/// Shield mechanic definition for a boss entity (mirrors baras_core::dsl::ShieldDefinition)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShieldDefinition {
    pub label: String,
    pub start_trigger: Trigger,
    pub end_trigger: Trigger,
    #[serde(default)]
    pub total: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hp: Vec<ShieldHpEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_ability_id: Option<u64>,
}

/// Entity definition (mirrors baras_core::dsl::EntityDefinition)
/// NOTE: triggers_encounter and show_on_hp_overlay are Option<bool> to match backend
/// - None means "use is_boss value as default"
/// - Some(true/false) means explicitly set
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityDefinition {
    pub name: String,
    #[serde(default)]
    pub ids: Vec<i64>,
    #[serde(default)]
    pub is_boss: bool,
    /// Defaults to is_boss if None
    #[serde(default)]
    pub triggers_encounter: Option<bool>,
    #[serde(default)]
    pub is_kill_target: bool,
    /// Defaults to is_boss if None
    #[serde(default)]
    pub show_on_hp_overlay: Option<bool>,
    #[serde(default)]
    pub hp_markers: Vec<HpMarker>,
    #[serde(default)]
    pub shields: Vec<ShieldDefinition>,
    /// HP% at which this entity is "pushed" out of combat (health bar removed)
    #[serde(default)]
    pub pushes_at: Option<f32>,
    /// Whether a pushed entity's bar comes back if it heals above `pushes_at`
    #[serde(default = "crate::utils::default_true")]
    pub can_return: bool,
    /// A second live instance of this entity mid-encounter means a boss reset
    #[serde(default)]
    pub single_instance: bool,
}

/// Unified encounter item enum for CRUD operations (mirrors backend EncounterItem)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "item_type", rename_all = "snake_case")]
pub enum EncounterItem {
    Timer(BossTimerDefinition),
    Phase(PhaseDefinition),
    Counter(CounterDefinition),
    Challenge(ChallengeDefinition),
    Entity(EntityDefinition),
}

// ─────────────────────────────────────────────────────────────────────────────
// Encounter Editor Types
// ─────────────────────────────────────────────────────────────────────────────

/// Area summary for lazy-loading encounter editor
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaListItem {
    pub name: String,
    pub area_id: i64,
    pub file_path: String,
    pub category: String,
    pub boss_count: usize,
    pub timer_count: usize,
    #[serde(default)]
    pub is_user: bool,
}

// ─────────────────────────────────────────────────────────────────────────────
// Effect Editor Types
// ─────────────────────────────────────────────────────────────────────────────

/// Which overlay should display this effect
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayTarget {
    #[default]
    None,
    RaidFrames,
    #[serde(alias = "personal_buffs")]
    EffectsA,
    #[serde(alias = "personal_debuffs")]
    EffectsB,
    EffectsC,
    Cooldowns,
    CooldownsB,
    DotTracker,
    BossHealth,
    EffectsOverlay,
}

impl DisplayTarget {
    pub fn label(&self) -> &'static str {
        match self {
            Self::None => "None",
            Self::RaidFrames => "Raid Frames",
            Self::EffectsA => "Effects A",
            Self::EffectsB => "Effects B",
            Self::EffectsC => "Effects C",
            Self::Cooldowns => "Cooldowns A",
            Self::CooldownsB => "Cooldowns B",
            Self::DotTracker => "DOT Tracker",
            Self::BossHealth => "Boss HP Bar",
            Self::EffectsOverlay => "Effects Overlay",
        }
    }

    pub fn all() -> &'static [DisplayTarget] {
        &[
            Self::None,
            Self::RaidFrames,
            Self::EffectsA,
            Self::EffectsB,
            Self::EffectsC,
            Self::Cooldowns,
            Self::CooldownsB,
            Self::DotTracker,
            Self::BossHealth,
        ]
    }
}

// Re-export AlertTrigger from shared types crate
pub use baras_types::AlertTrigger;

/// Context-specific labels for AlertTrigger in effect UIs.
pub fn effect_alert_label(trigger: &AlertTrigger) -> &'static str {
    match trigger {
        AlertTrigger::None => "None",
        AlertTrigger::OnApply => "Effect Start",
        AlertTrigger::OnExpire => "Effect End",
        AlertTrigger::Countdown => "Countdown",
    }
}

/// Context-specific labels for AlertTrigger in timer UIs.
pub fn timer_alert_label(trigger: &AlertTrigger) -> &'static str {
    match trigger {
        AlertTrigger::None => "None",
        AlertTrigger::OnApply => "Timer Start",
        AlertTrigger::OnExpire => "Timer End",
        AlertTrigger::Countdown => "Countdown",
    }
}

/// Effect item for the effect editor list view (matches backend EffectListItem)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectListItem {
    // Identity
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub display_text: Option<String>,
    /// Free-text note, shown in the editor only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Whether this effect has a user override (vs bundled-only)
    #[serde(default)]
    pub is_user_override: bool,
    /// Whether this effect exists in the bundled defaults
    #[serde(default)]
    pub is_bundled: bool,

    // Core
    pub enabled: bool,
    pub trigger: Trigger,

    // If true, ignore game EffectRemoved - use duration_secs only
    // Note: Cooldowns always ignore effect removed events
    #[serde(default)]
    pub ignore_effect_removed: bool,

    // Matching - abilities that refresh the effect duration
    pub refresh_abilities: Vec<RefreshAbility>,

    // AoE refresh - use damage correlation for multi-target refresh detection
    #[serde(default)]
    pub is_aoe_refresh: bool,
    #[serde(default)]
    pub aoe_refresh_immediate: bool,

    // Duration
    pub duration_secs: Option<f32>,
    #[serde(default)]
    pub is_refreshed_on_modify: bool,
    // Game keeps one instance per target across all sources (Kolto Shell/Trauma Probe)
    #[serde(default)]
    pub single_instance_per_target: bool,
    // Charges applied on late registration; must round-trip or editor saves wipe it
    #[serde(default)]
    pub default_charges: Option<u8>,

    // Display
    pub color: Option<[u8; 4]>,
    #[serde(default)]
    pub show_at_secs: f32,

    // Display routing
    #[serde(default, alias = "display_target")]
    pub display_targets: Vec<DisplayTarget>,
    #[serde(default)]
    pub icon_ability_id: Option<u64>,
    #[serde(default = "crate::utils::default_true")]
    pub show_icon: bool,
    /// Display source entity name on personal overlays
    #[serde(default)]
    pub display_source: bool,
    /// Display target entity name on personal overlays
    #[serde(default)]
    pub show_target: bool,
    /// Pin on overlay for matching disciplines; desaturated while inactive
    #[serde(default)]
    pub track_uptime: bool,
    /// With track_uptime: hide placeholder until first application this session
    #[serde(default)]
    pub track_uptime_after_first: bool,
    /// Emphasize stacks for this effect (ORed with overlay setting)
    #[serde(default)]
    pub stack_priority: bool,
    /// Show countdown text for this effect (ANDed with overlay setting)
    #[serde(default = "crate::utils::default_true")]
    pub show_countdown: bool,
    /// Always show a stack count, floored at 1
    #[serde(default)]
    pub show_single_stack: bool,

    // Duration modifiers
    #[serde(default)]
    pub is_affected_by_alacrity: bool,
    #[serde(default)]
    pub cooldown_ready_secs: f32,

    // Discipline scoping
    /// Disciplines this effect is scoped to (empty = all)
    #[serde(default)]
    pub disciplines: Vec<String>,
    /// Source entity discipline/role filter (empty = no constraint)
    #[serde(default)]
    pub source_disciplines: Vec<String>,
    /// Target entity discipline/role filter (empty = no constraint)
    #[serde(default)]
    pub target_disciplines: Vec<String>,

    // Behavior
    #[serde(default)]
    pub ignore_refreshes: bool,
    #[serde(default)]
    pub refresh_scope: RefreshScope,
    #[serde(default)]
    pub persist_past_death: bool,
    #[serde(default)]
    pub track_outside_combat: bool,

    // Timer integration
    pub on_apply_trigger_timer: Option<String>,
    pub on_expire_trigger_timer: Option<String>,

    // Alerts
    #[serde(default)]
    pub is_alert: bool,
    #[serde(default)]
    pub alert_text: Option<String>,
    #[serde(default)]
    pub alert_on: AlertTrigger,
    /// When `alert_on == Countdown`, the trailing window (in seconds, 0..10)
    /// during which the live-updating alert is shown.
    #[serde(default)]
    pub alert_countdown_secs: Option<f32>,
    /// Play the sound and show alert text once when stacks reach this count.
    #[serde(default)]
    pub alert_at_stacks: Option<u8>,

    // Audio
    #[serde(default)]
    pub audio: AudioConfig,

    // Modifiers
    #[serde(default)]
    pub modifiers: Vec<EffectModifier>,
}

// ─────────────────────────────────────────────────────────────────────────────
// Encounter Editor Types (Phases, Counters, Challenges, Entities)
// ─────────────────────────────────────────────────────────────────────────────

/// Comparison operators for counter conditions
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonOp {
    #[default]
    Eq,
    Lt,
    Gt,
    Lte,
    Gte,
    Ne,
}

impl ComparisonOp {
    /// Display symbol for use in UI labels (e.g. option text).
    pub fn label(&self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Lte => "\u{2264}",
            Self::Gte => "\u{2265}",
            Self::Ne => "\u{2260}",
        }
    }

    /// Stable string key for use in `<select>` values and serialization round-trips.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Lt => "lt",
            Self::Gt => "gt",
            Self::Lte => "lte",
            Self::Gte => "gte",
            Self::Ne => "ne",
        }
    }

    /// Parse from a string key produced by [`as_str`](Self::as_str).
    /// Falls back to `fallback` for unrecognized values.
    pub fn from_str_or(s: &str, fallback: Self) -> Self {
        match s {
            "eq" => Self::Eq,
            "lt" => Self::Lt,
            "gt" => Self::Gt,
            "lte" => Self::Lte,
            "gte" => Self::Gte,
            "ne" => Self::Ne,
            _ => fallback,
        }
    }

    pub fn all() -> &'static [ComparisonOp] {
        &[Self::Eq, Self::Lt, Self::Gt, Self::Lte, Self::Gte, Self::Ne]
    }
}

/// Counter condition for timer/phase guards
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CounterCondition {
    pub counter_id: String,
    #[serde(default)]
    pub operator: ComparisonOp,
    pub value: u32,
}

/// Default operator for TimerTimeRemaining (gte — "at least N seconds remaining").
fn default_gte() -> ComparisonOp {
    ComparisonOp::Gte
}

/// State-based condition for gating triggers, timers, phases, and victory triggers.
///
/// Unlike triggers (which fire on events), conditions check current encounter state.
/// Supports recursive composition via `AllOf`, `AnyOf`, and `Not`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Condition {
    /// True when the encounter is in one of the specified phases.
    PhaseActive { phase_ids: Vec<String> },
    /// True when a counter satisfies the comparison.
    CounterCompare {
        counter_id: String,
        #[serde(default)]
        operator: ComparisonOp,
        value: u32,
    },
    /// True when one counter's value satisfies the comparison against another counter's value.
    CounterCompareCounter {
        counter_id: String,
        #[serde(default)]
        operator: ComparisonOp,
        other_counter_id: String,
    },
    /// True when a timer's remaining time satisfies the comparison.
    /// Inactive timers are treated as having 0.0 seconds remaining.
    TimerTimeRemaining {
        timer_id: String,
        #[serde(default = "default_gte")]
        operator: ComparisonOp,
        value: f32,
    },
    /// All sub-conditions must be true (AND logic).
    AllOf { conditions: Vec<Condition> },
    /// Any sub-condition must be true (OR logic).
    AnyOf { conditions: Vec<Condition> },
    /// Negation: true when the inner condition is false.
    Not { condition: Box<Condition> },
}

impl Condition {
    /// Returns the snake_case type name for this condition.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::PhaseActive { .. } => "phase_active",
            Self::CounterCompare { .. } => "counter_compare",
            Self::CounterCompareCounter { .. } => "counter_compare_counter",
            Self::TimerTimeRemaining { .. } => "timer_time_remaining",
            Self::AllOf { .. } => "all_of",
            Self::AnyOf { .. } => "any_of",
            Self::Not { .. } => "not",
        }
    }
}

/// Challenge metric types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeMetric {
    Damage,
    Healing,
    EffectiveHealing,
    DamageTaken,
    HealingTaken,
    AbilityCount,
    EffectCount,
    EffectStacks,
    DamageAbsorbed,
    InterruptCount,
}

impl ChallengeMetric {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Damage => "Damage",
            Self::Healing => "Healing",
            Self::EffectiveHealing => "Effective Healing",
            Self::DamageTaken => "Damage Taken",
            Self::HealingTaken => "Healing Taken",
            Self::AbilityCount => "Ability Count",
            Self::EffectCount => "Effect Count",
            Self::EffectStacks => "Effect Stacks",
            Self::DamageAbsorbed => "Damage Absorbed",
            Self::InterruptCount => "Interrupt Count",
        }
    }

    pub fn all() -> &'static [ChallengeMetric] {
        &[
            Self::Damage,
            Self::Healing,
            Self::EffectiveHealing,
            Self::DamageTaken,
            Self::HealingTaken,
            Self::AbilityCount,
            Self::EffectCount,
            Self::EffectStacks,
            Self::DamageAbsorbed,
            Self::InterruptCount,
        ]
    }
}

/// Challenge condition types
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChallengeCondition {
    Phase {
        phase_ids: Vec<String>,
    },
    Source {
        #[serde(rename = "match")]
        matcher: EntityFilter,
    },
    Target {
        #[serde(rename = "match")]
        matcher: EntityFilter,
    },
    Ability {
        ability_ids: Vec<u64>,
    },
    Effect {
        effect_ids: Vec<u64>,
    },
    Counter {
        counter_id: String,
        operator: ComparisonOp,
        value: u32,
    },
    BossHpRange {
        #[serde(default)]
        min_hp: Option<f32>,
        #[serde(default)]
        max_hp: Option<f32>,
        #[serde(default)]
        npc_id: Option<i64>,
    },
}

impl ChallengeCondition {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Phase { .. } => "Phase",
            Self::Source { .. } => "Source",
            Self::Target { .. } => "Target",
            Self::Ability { .. } => "Ability",
            Self::Effect { .. } => "Effect",
            Self::Counter { .. } => "Counter",
            Self::BossHpRange { .. } => "Boss HP Range",
        }
    }
}

/// Boss item for full editing
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BossEditItem {
    pub id: String,
    pub name: String,
    pub area_name: String,
    pub area_id: i64,
    pub file_path: String,
    #[serde(default)]
    pub difficulties: Vec<String>,
}

/// Request to create a new area
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAreaRequest {
    pub name: String,
    pub area_id: i64,
    #[serde(default = "default_area_type")]
    pub area_type: String,
}

fn default_area_type() -> String {
    "operation".to_string()
}

// ─────────────────────────────────────────────────────────────────────────────
// Export/Import Types
// ─────────────────────────────────────────────────────────────────────────────

/// Export result from backend
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub toml: String,
    pub is_bundled: bool,
}

/// Item-level diff entry for import preview
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportItemDiff {
    pub item_type: String,
    pub name: String,
    pub id: String,
}

/// Per-boss preview for import
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportBossPreview {
    pub boss_id: String,
    pub boss_name: String,
    pub is_new_boss: bool,
    pub items_to_replace: Vec<ImportItemDiff>,
    pub items_to_add: Vec<ImportItemDiff>,
    pub items_unchanged: usize,
}

/// Full import preview response
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub source_area_name: Option<String>,
    pub bosses: Vec<ImportBossPreview>,
    pub is_new_area: bool,
    pub errors: Vec<String>,
}

/// Effect import diff entry
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectImportDiff {
    pub id: String,
    pub name: String,
    #[serde(default, alias = "displayTarget")]
    pub display_targets: Vec<DisplayTarget>,
}

/// Effect import preview response
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectImportPreview {
    pub effects_to_replace: Vec<EffectImportDiff>,
    pub effects_to_add: Vec<EffectImportDiff>,
    pub effects_unchanged: usize,
    pub errors: Vec<String>,
}

/// What the one-time timer preference migration did (`TimerMigrationReport`)
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize)]
pub struct TimerPrefsNotice {
    #[serde(default)]
    pub prefs_set: usize,
    #[serde(default)]
    pub copies_removed: usize,
    /// (custom file, boss id, timer id)
    #[serde(default)]
    pub pinned: Vec<(String, String, String)>,
    #[serde(default)]
    pub skipped_files: Vec<String>,
}
