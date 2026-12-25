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
    PositionOp, RaidOverlaySettings, RefreshAbility, RefreshScope, RefreshTrigger, SoundCategory, StackAggregation,
    TimerDisplayTarget, TimerOverlayConfig, Trigger, WEB_OVERLAY_URL,
};
pub use baras_types::{
    AreaListItem, AreaVisitInfo, BossEditItem, BossWithPathResponse as BossWithPath, ChangelogResponse,
    DefinitionProblem, ExportResult, ImportItemDiff, ImportPreview, LogFileInfo, NewAreaRequest, OverlayStatus,
    SessionEvent, SessionInfo,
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

pub use baras_types::{AlertTrigger, EffectImportDiff, EffectImportPreview, EffectListItem};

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
