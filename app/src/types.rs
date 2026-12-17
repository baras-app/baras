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
// Encounter definition types
pub use baras_types::{
    AudioConfig, BossEncounterDefinition, BossTimerDefinition, ChallengeCondition, ChallengeDefinition,
    ChallengeMetric, ComparisonOp, Condition, CounterCondition, CounterDefinition, EncounterItem, EntityDefinition,
    HpMarker, PhaseDefinition, ShieldDefinition, ShieldHpEntry,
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
// Encounter Editor Responses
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
// Encounter Editor Types (Phases, Counters, Challenges, Entities)
// ─────────────────────────────────────────────────────────────────────────────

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
