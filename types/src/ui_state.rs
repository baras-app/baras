use crate::{BreakdownMode, DataTab, LogEventCategory, RaidDebuff, ThreatEventKind, TimeRange, history};
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// UI Session State - persists across tab switches
// ─────────────────────────────────────────────────────────────────────────────

/// In-memory only
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UiSessionState {
    pub active_tab: MainTab,
    pub data_explorer: DataExplorerState,
    pub combat_log: CombatLogSessionState,
    pub encounter_builder: EncounterBuilderState,
    pub effects_editor: EffectsEditorState,
    pub history: history::HistoryState,
    pub european_number_format: bool,
    pub parsely_percentiles: bool,
}

impl UiSessionState {
    pub fn reset_session(&mut self) {
        self.data_explorer.reset_session();
        self.combat_log.reset_session();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MainTab {
    #[default]
    DataExplorer,
    Overlays,
    EncounterBuilder,
    Effects,
    BossStats,
    RaidSummaries,
    LogManagement,
    Characters,
    PvpStats,
    DummyStats,
    Settings,
}

impl MainTab {
    pub fn history_view(self) -> Option<history::HistorySubTab> {
        match self {
            MainTab::BossStats => Some(history::HistorySubTab::Overview),
            MainTab::RaidSummaries => Some(history::HistorySubTab::Operations),
            MainTab::LogManagement => Some(history::HistorySubTab::Library),
            MainTab::PvpStats => Some(history::HistorySubTab::Pvp),
            MainTab::DummyStats => Some(history::HistorySubTab::Dummy),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            MainTab::DataExplorer => "explorer",
            MainTab::Overlays => "overlays",
            MainTab::EncounterBuilder => "timers",
            MainTab::Effects => "effects",
            MainTab::BossStats => "boss_stats",
            MainTab::RaidSummaries => "raid_summaries",
            MainTab::LogManagement => "log_management",
            MainTab::Characters => "characters",
            MainTab::PvpStats => "pvp_stats",
            MainTab::DummyStats => "dummy_stats",
            MainTab::Settings => "settings",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewMode {
    #[default]
    Overview,
    Charts,
    CombatLog,
    Detailed(DataTab),
    Rotation,
    Usage,
    Uptime,
    RaidDebuffs,
    Aggro,
    Replay,
}

impl ViewMode {
    pub fn tab(&self) -> Option<DataTab> {
        match self {
            ViewMode::Detailed(tab) => Some(*tab),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortColumn {
    Target,
    Ability,
    #[default]
    Total,
    Percent,
    Rate,
    Hits,
    Avg,
    CritPct,
    MissPct,
    AvgHit,
    AvgCrit,
    Activations,
    Effective,
    EffectivePct,
    ShieldTotal,
    Sps,
    AttackType,
    DamageType,
    ShldPct,
    Absorbed,
    MaxHit,
    AvgPerActivation,
    AvgPerActivationEff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageSortColumn {
    Ability,
    #[default]
    CastCount,
    FirstCast,
    LastCast,
    AvgTime,
    MedianTime,
    MinTime,
    MaxTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortDirection {
    #[default]
    Desc,
    Asc,
}

impl SortDirection {
    pub fn sql(&self) -> &'static str {
        match self {
            SortDirection::Asc => "ASC",
            SortDirection::Desc => "DESC",
        }
    }

    pub fn toggle(&self) -> Self {
        match self {
            SortDirection::Asc => SortDirection::Desc,
            SortDirection::Desc => SortDirection::Asc,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatLogSortColumn {
    #[default]
    Time,
    Source,
    Target,
    Type,
    Ability,
    Effect,
    Value,
    Absorbed,
    Overheal,
    Threat,
}

impl CombatLogSortColumn {
    pub fn sql_column(&self) -> &'static str {
        match self {
            CombatLogSortColumn::Time => "combat_time_secs",
            CombatLogSortColumn::Source => "source_name",
            CombatLogSortColumn::Target => "target_name",
            CombatLogSortColumn::Type => "effect_type_id",
            CombatLogSortColumn::Ability => "ability_name",
            CombatLogSortColumn::Effect => "effect_name",
            CombatLogSortColumn::Value => "COALESCE(dmg_effective, 0) + COALESCE(heal_effective, 0)",
            CombatLogSortColumn::Absorbed => "COALESCE(dmg_absorbed, 0)",
            CombatLogSortColumn::Overheal => "GREATEST(COALESCE(heal_amount, 0) - COALESCE(heal_effective, 0), 0)",
            CombatLogSortColumn::Threat => "COALESCE(threat, 0.0)",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DataExplorerState {
    pub selected_encounter: Option<u32>,
    pub view_mode: ViewMode,
    pub selected_source: Option<String>,
    /// Set only when one NPC spawn among same-named copies; `None` keeps queries name-keyed
    pub selected_source_id: Option<i64>,
    pub breakdown_mode: BreakdownMode,
    pub show_players_only: bool,
    pub show_only_bosses: bool,
    /// Display only
    pub hide_percentiles: bool,
    pub sort_column: SortColumn,
    pub sort_direction: SortDirection,
    pub collapsed_sections: std::collections::HashSet<String>,
    pub time_range: TimeRange,
    pub selected_rotation_anchor: Option<i64>,
    pub usage_sort_column: UsageSortColumn,
    pub usage_sort_direction: SortDirection,
    pub auto_live: bool,
    pub overview_columns: crate::OverviewLayouts,
    pub enemy_views: EnemyViewsState,
}

/// Picks are enemy names: one missing from the shown encounter is ignored, and holds again where it exists
#[derive(Debug, Clone, PartialEq)]
pub struct EnemyViewsState {
    pub bosses_only: bool,
    /// A row (enemy), a column (debuff), or a cell (both)
    pub debuff_enemy: Option<String>,
    pub debuff: Option<RaidDebuff>,
    pub aggro_enemy: Option<String>,
    pub aggro_by_player: bool,
    /// None = every kind
    pub aggro_event_kind: Option<ThreatEventKind>,
}

impl Default for EnemyViewsState {
    fn default() -> Self {
        Self {
            bosses_only: true,
            debuff_enemy: None,
            debuff: None,
            aggro_enemy: None,
            aggro_by_player: false,
            aggro_event_kind: None,
        }
    }
}

impl Default for DataExplorerState {
    fn default() -> Self {
        Self {
            selected_encounter: None,
            view_mode: ViewMode::default(),
            selected_source: None,
            selected_source_id: None,
            breakdown_mode: BreakdownMode::ability_only(),
            show_players_only: true,
            show_only_bosses: false,
            hide_percentiles: false,
            sort_column: SortColumn::default(),
            sort_direction: SortDirection::default(),
            collapsed_sections: std::collections::HashSet::new(),
            time_range: TimeRange::default(),
            selected_rotation_anchor: None,
            usage_sort_column: UsageSortColumn::default(),
            usage_sort_direction: SortDirection::default(),
            auto_live: false,
            overview_columns: Default::default(),
            enemy_views: EnemyViewsState::default(),
        }
    }
}

impl DataExplorerState {
    pub fn reset_session(&mut self) {
        self.selected_encounter = None;
        self.selected_source = None;
        self.selected_source_id = None;
        self.time_range = TimeRange::default();
        self.selected_rotation_anchor = None;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CombatLogSessionState {
    pub encounter_idx: Option<u32>,
    pub source_filter: Option<String>,
    pub target_filter: Option<String>,
    pub search_text: String,
    /// Empty = all
    pub event_categories: Vec<LogEventCategory>,
    pub show_ids: bool,
    pub scroll_offset: f64,
    pub sort_column: CombatLogSortColumn,
    pub sort_direction: SortDirection,
}

impl Default for CombatLogSessionState {
    fn default() -> Self {
        Self {
            encounter_idx: None,
            source_filter: None,
            target_filter: None,
            search_text: String::new(),
            event_categories: Vec::new(),
            show_ids: true,
            scroll_offset: 0.0,
            sort_column: CombatLogSortColumn::default(),
            sort_direction: SortDirection::default(),
        }
    }
}

impl CombatLogSessionState {
    pub fn reset_session(&mut self) {
        self.encounter_idx = None;
        self.source_filter = None;
        self.target_filter = None;
        self.search_text = String::new();
        self.scroll_offset = 0.0;
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EncounterBuilderState {
    pub selected_area_path: Option<String>,
    pub selected_area_name: Option<String>,
    pub expanded_boss: Option<String>,
    pub active_boss_tab: Option<String>,
    pub area_filter: String,
    pub expanded_timer: Option<String>,
    pub expanded_phase: Option<String>,
    pub expanded_counter: Option<String>,
    pub expanded_challenge: Option<String>,
    pub expanded_entity: Option<String>,
    pub hide_disabled_timers: bool,
    pub hide_disabled_phases: bool,
    pub hide_disabled_counters: bool,
    pub sidebar_collapsed: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EffectsEditorState {
    pub expanded_effect: Option<String>,
    pub search_query: String,
    pub hide_disabled_effects: bool,
    pub filters: EffectFilters,
    pub sidebar_collapsed: bool,
}

/// Discipline-tied effects, general ones (no discipline, live on every class), or both
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum EffectScope {
    #[default]
    Both,
    ClassOnly,
    GeneralOnly,
}

/// Empty / `None` = all
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EffectFilters {
    pub origin: Option<String>,
    pub overlays: Vec<String>,
    /// Class pair label, "All classes" or "Unassigned"; `None` = the logged-in character's class
    pub class: Option<String>,
    pub scope: EffectScope,
}
