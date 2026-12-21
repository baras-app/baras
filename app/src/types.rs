use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Re-exports from baras-types (shared with backend)
// ─────────────────────────────────────────────────────────────────────────────

pub use baras_types::{
    AbilityNaming, AbilitySelector, AppConfig, BossHealthConfig, ChallengeColumns, ChallengeLayout, ChargeDirection,
    ClassColorConfig, ClassIconMode, Color, CooldownTrackerConfig, DataTab, DisplayTarget, DotTrackerConfig,
    EffectModifier, EffectSelector, EffectStackConfig, EffectsConfig, EffectsLayout, EntityFilter, EntitySelector,
    IconPosition, LeadIn, MAX_PROFILES, MetricType, MirrorAbility, MitigationType, OverlayAppearanceConfig,
    OverlaySettings, OverlayStepPatch, OverlayType, PersonalStat, PositionAxis, PositionConstraint, PositionEntity,
    PositionOp, RaidOverlaySettings, RefreshAbility, RefreshScope, RefreshTrigger, SortDirection, SoundCategory,
    StackAggregation, TimerDisplayTarget, TimerOverlayConfig, Trigger, WEB_OVERLAY_URL,
};
pub use baras_types::{
    AreaListItem, AreaVisitInfo, BossEditItem, BossWithPathResponse as BossWithPath, ChangelogResponse, ExportResult,
    ImportItemDiff, ImportPreview, LogFileInfo, NewAreaRequest, OverlayStatus, SessionEvent, SessionInfo,
};
pub use baras_types::{
    AudioConfig, BossTimerDefinition, ChallengeCondition, ChallengeDefinition, ChallengeMetric, ComparisonOp,
    Condition, CounterCondition, CounterDefinition, EncounterItem, EntityDefinition, HpMarker, PhaseDefinition,
    ShieldDefinition, ShieldHpEntry,
};

pub type TimerTrigger = Trigger;

// UI-only state types, defined with the store in `state::ui`
pub use crate::state::Ui;
pub use crate::state::ui::{
    CombatLogSessionState, EffectFilters, EffectScope, EnemyViewsState, MainTab, SortColumn, UiSessionState,
    UsageSortColumn, ViewMode,
};

// ─────────────────────────────────────────────────────────────────────────────
// Frontend-Only Types
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

// ─────────────────────────────────────────────────────────────────────────────
// Effect Editor Types
// ─────────────────────────────────────────────────────────────────────────────

pub use baras_types::AlertTrigger;

pub fn effect_alert_label(trigger: &AlertTrigger) -> &'static str {
    match trigger {
        AlertTrigger::None => "None",
        AlertTrigger::OnApply => "Effect Start",
        AlertTrigger::OnExpire => "Effect End",
        AlertTrigger::Countdown => "Countdown",
    }
}

pub fn timer_alert_label(trigger: &AlertTrigger) -> &'static str {
    match trigger {
        AlertTrigger::None => "None",
        AlertTrigger::OnApply => "Timer Start",
        AlertTrigger::OnExpire => "Timer End",
        AlertTrigger::Countdown => "Countdown",
    }
}

/// Matches the backend's EffectListItem
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectListItem {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub display_text: Option<String>,
    /// Shown in the editor only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default)]
    pub is_user_override: bool,
    #[serde(default)]
    pub is_bundled: bool,
    pub enabled: bool,
    pub trigger: Trigger,

    // Ignore game EffectRemoved, use duration_secs only (cooldowns always do)
    #[serde(default)]
    pub ignore_effect_removed: bool,
    pub refresh_abilities: Vec<RefreshAbility>,

    // AoE refresh - use damage correlation for multi-target refresh detection
    #[serde(default)]
    pub is_aoe_refresh: bool,
    #[serde(default)]
    pub aoe_refresh_immediate: bool,
    pub duration_secs: Option<f32>,
    #[serde(default)]
    pub is_refreshed_on_modify: bool,
    // Game keeps one instance per target across all sources (Kolto Shell/Trauma Probe)
    #[serde(default)]
    pub single_instance_per_target: bool,
    // Charges applied on late registration; must round-trip or editor saves wipe it
    #[serde(default)]
    pub default_charges: Option<u8>,
    pub color: Option<[u8; 4]>,
    #[serde(default)]
    pub show_at_secs: f32,
    #[serde(default, alias = "display_target")]
    pub display_targets: Vec<DisplayTarget>,
    #[serde(default)]
    pub icon_ability_id: Option<u64>,
    #[serde(default = "crate::utils::default_true")]
    pub show_icon: bool,
    #[serde(default)]
    pub display_source: bool,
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
    #[serde(default)]
    pub is_affected_by_alacrity: bool,
    #[serde(default)]
    pub cooldown_ready_secs: f32,
    /// Empty = all
    #[serde(default)]
    pub disciplines: Vec<String>,
    /// Empty = no constraint
    #[serde(default)]
    pub source_disciplines: Vec<String>,
    /// Empty = no constraint
    #[serde(default)]
    pub target_disciplines: Vec<String>,
    #[serde(default)]
    pub ignore_refreshes: bool,
    #[serde(default)]
    pub refresh_scope: RefreshScope,
    #[serde(default)]
    pub persist_past_death: bool,
    #[serde(default)]
    pub track_outside_combat: bool,
    pub on_apply_trigger_timer: Option<String>,
    pub on_expire_trigger_timer: Option<String>,
    #[serde(default)]
    pub is_alert: bool,
    #[serde(default)]
    pub alert_text: Option<String>,
    #[serde(default)]
    pub alert_on: AlertTrigger,
    /// With `alert_on == Countdown`: the trailing window (seconds, 0..10) the live alert shows
    #[serde(default)]
    pub alert_countdown_secs: Option<f32>,
    #[serde(default)]
    pub audio: AudioConfig,
    #[serde(default)]
    pub modifiers: Vec<EffectModifier>,
}

// ─────────────────────────────────────────────────────────────────────────────
// Effect Import Types
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectImportDiff {
    pub id: String,
    pub name: String,
    #[serde(default, alias = "displayTarget")]
    pub display_targets: Vec<DisplayTarget>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectImportPreview {
    pub effects_to_replace: Vec<EffectImportDiff>,
    pub effects_to_add: Vec<EffectImportDiff>,
    pub effects_unchanged: usize,
    pub errors: Vec<String>,
}

/// `TimerMigrationReport`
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
