//! Frontend type definitions
//!
//! Contains types used by the Dioxus frontend: re-exports from baras-types and
//! the command request/response shapes that still mirror the Tauri backend.

use serde::{Deserialize, Serialize};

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
    DisplayTarget,
    DotTrackerConfig,
    EffectFilters,
    EffectModifier,
    EffectScope,
    EffectSelector,
    EffectStackConfig,
    EffectsConfig,
    EffectsLayout,
    EnemyViewsState,
    EntityFilter,
    EntitySelector,
    IconPosition,
    LeadIn,
    MAX_PROFILES,
    MainTab,
    MetricType,
    MirrorAbility,
    MitigationType,
    OverlayAppearanceConfig,
    OverlaySettings,
    OverlayStepPatch,
    OverlayType,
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
    TimerDisplayTarget,
    TimerOverlayConfig,
    // Trigger type (shared across timers, phases, counters)
    Trigger,
    UiSessionState,
    UsageSortColumn,
    ViewMode,
    WEB_OVERLAY_URL,
};
// Command request and response shapes
pub use baras_types::{
    AreaListItem, AreaVisitInfo, BossEditItem, BossWithPathResponse as BossWithPath, ChangelogResponse, ExportResult,
    ImportItemDiff, ImportPreview, LogFileInfo, NewAreaRequest, OverlayStatus, SessionInfo,
};
// Encounter definition types
pub use baras_types::{
    AudioConfig, BossTimerDefinition, ChallengeCondition, ChallengeDefinition, ChallengeMetric, ComparisonOp,
    Condition, CounterCondition, CounterDefinition, EncounterItem, EntityDefinition, HpMarker, PhaseDefinition,
    ShieldDefinition, ShieldHpEntry,
};

// Type alias for context-specific trigger usage
pub type TimerTrigger = Trigger;

// ─────────────────────────────────────────────────────────────────────────────
// Frontend-Only Types
// ─────────────────────────────────────────────────────────────────────────────

/// Update availability info from backend
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

// ─────────────────────────────────────────────────────────────────────────────
// Effect Editor Types
// ─────────────────────────────────────────────────────────────────────────────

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

    // Audio
    #[serde(default)]
    pub audio: AudioConfig,

    // Modifiers
    #[serde(default)]
    pub modifiers: Vec<EffectModifier>,
}

// ─────────────────────────────────────────────────────────────────────────────
// Effect Import Types
// ─────────────────────────────────────────────────────────────────────────────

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
