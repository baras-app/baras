//! Data query commands for the encounter explorer.
//!
//! Provides SQL-based queries over encounter data using DataFusion.

use baras_core::query::{
    AbilityBreakdown, AbilityUsageRow, BreakdownMode, CombatLogFilters, CombatLogFindMatch, CombatLogRow,
    CombatLogSortColumn, DamageTakenSummary, DataTab, EffectChartData, EffectUptimeCell, EffectWindow,
    EncounterTimeline, EntityBreakdown, GroupMetric, GroupTimeSeries, HpPoint, NpcHealthRow, PlayerDeath,
    RaidDebuffReport, RaidOverviewRow, ReplayData, RotationAnalysis, SortDirection, ThreatReport, TimeRange,
    TimeSeriesPoint,
};
use tauri::State;

use crate::service::ServiceHandle;

/// Query ability breakdown for an encounter and data tab.
/// Pass encounter_idx for historical, or None for live encounter.
#[tauri::command]
pub async fn query_breakdown(
    handle: State<'_, ServiceHandle>,
    tab: DataTab,
    encounter_idx: Option<u32>,
    entity_name: Option<String>,
    entity_id: Option<i64>,
    time_range: Option<TimeRange>,
    entity_types: Option<Vec<String>>,
    breakdown_mode: Option<BreakdownMode>,
    duration_secs: Option<f32>,
) -> Result<Vec<AbilityBreakdown>, String> {
    let types: Option<Vec<&str>> = entity_types.as_ref().map(|v| v.iter().map(String::as_str).collect());
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .query_breakdown(
            tab,
            entity_name.as_deref(),
            entity_id,
            time_range.as_ref(),
            types.as_deref(),
            breakdown_mode.as_ref(),
            duration_secs,
        )
        .await
}

/// Query damage/healing breakdown by entity for a data tab.
#[tauri::command]
pub async fn query_entity_breakdown(
    handle: State<'_, ServiceHandle>,
    tab: DataTab,
    encounter_idx: Option<u32>,
    time_range: Option<TimeRange>,
) -> Result<Vec<EntityBreakdown>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .breakdown_by_entity(tab, time_range.as_ref())
        .await
}

/// Query raid overview - aggregated stats per player.
#[tauri::command]
pub async fn query_raid_overview(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    time_range: Option<TimeRange>,
    duration_secs: Option<f32>,
) -> Result<Vec<RaidOverviewRow>, String> {
    handle
        .query_raid_overview(encounter_idx, time_range, duration_secs)
        .await
}

/// Query DPS over time with specified bucket size.
#[tauri::command]
pub async fn query_dps_over_time(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    bucket_ms: i64,
    source_name: Option<String>,
    time_range: Option<TimeRange>,
) -> Result<Vec<TimeSeriesPoint>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .dps_over_time(bucket_ms, source_name.as_deref(), time_range.as_ref())
        .await
}

/// Every player's metric over time, for the Overview's group chart.
#[tauri::command]
pub async fn query_group_over_time(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    bucket_ms: i64,
    metric: GroupMetric,
    time_range: Option<TimeRange>,
) -> Result<GroupTimeSeries, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .group_over_time(bucket_ms, metric, time_range.as_ref(), None)
        .await
}

/// Every effect a source applied, uptime per target.
#[tauri::command]
pub async fn query_effect_uptime_by_target(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    source: String,
    time_range: Option<TimeRange>,
    duration_secs: f32,
) -> Result<Vec<EffectUptimeCell>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .effect_uptime_by_target(&source, time_range.as_ref(), duration_secs)
        .await
}

/// What landed on a player while their own defensives were up.
#[tauri::command]
pub async fn query_defensive_windows(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    player: String,
    time_range: Option<TimeRange>,
    duration_secs: f32,
) -> Result<baras_types::DefensiveReport, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .defensive_windows(&player, time_range.as_ref(), duration_secs)
        .await
}

/// Movement, casts and effects of the whole fight (Replay tab).
#[tauri::command]
pub async fn query_replay(handle: State<'_, ServiceHandle>, encounter_idx: Option<u32>) -> Result<ReplayData, String> {
    handle.query_replay(encounter_idx).await
}

/// Uptime of each standard raid debuff on every enemy.
#[tauri::command]
pub async fn query_raid_debuffs(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    time_range: Option<TimeRange>,
) -> Result<RaidDebuffReport, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .raid_debuffs(time_range.as_ref())
        .await
}

/// Enemy and player targets over the whole fight, taunts and threat drops.
/// The fight's report is clipped to a range on the frontend, so a range change
/// never re-runs it.
#[tauri::command]
pub async fn query_threat_report(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
) -> Result<ThreatReport, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .threat_report()
        .await
}

/// Get encounter timeline with phase segments.
#[tauri::command]
pub async fn query_encounter_timeline(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
) -> Result<EncounterTimeline, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .encounter_timeline()
        .await
}

/// Query HPS over time with specified bucket size.
#[tauri::command]
pub async fn query_hps_over_time(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    bucket_ms: i64,
    source_name: Option<String>,
    time_range: Option<TimeRange>,
) -> Result<Vec<TimeSeriesPoint>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .hps_over_time(bucket_ms, source_name.as_deref(), time_range.as_ref())
        .await
}

/// Query EHPS (effective healing) over time with specified bucket size.
#[tauri::command]
pub async fn query_ehps_over_time(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    bucket_ms: i64,
    source_name: Option<String>,
    time_range: Option<TimeRange>,
) -> Result<Vec<TimeSeriesPoint>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .ehps_over_time(bucket_ms, source_name.as_deref(), time_range.as_ref())
        .await
}

/// Query EHT (effective healing taken) over time with specified bucket size.
#[tauri::command]
pub async fn query_eht_over_time(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    bucket_ms: i64,
    target_name: Option<String>,
    time_range: Option<TimeRange>,
) -> Result<Vec<TimeSeriesPoint>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .eht_over_time(bucket_ms, target_name.as_deref(), time_range.as_ref())
        .await
}

/// Query HP% over time with specified bucket size.
#[tauri::command]
pub async fn query_hp_over_time(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    bucket_ms: i64,
    target_name: Option<String>,
    time_range: Option<TimeRange>,
) -> Result<Vec<HpPoint>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .hp_over_time(bucket_ms, target_name.as_deref(), time_range.as_ref())
        .await
}

/// Query DTPS over time with specified bucket size.
#[tauri::command]
pub async fn query_dtps_over_time(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    bucket_ms: i64,
    target_name: Option<String>,
    time_range: Option<TimeRange>,
) -> Result<Vec<TimeSeriesPoint>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .dtps_over_time(bucket_ms, target_name.as_deref(), time_range.as_ref())
        .await
}

/// Query effect uptime statistics for charts panel.
#[tauri::command]
pub async fn query_effect_uptime(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    target_name: Option<String>,
    time_range: Option<TimeRange>,
    duration_secs: f32,
    source_filter: Option<String>,
) -> Result<Vec<EffectChartData>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .query_effect_uptime(
            target_name.as_deref(),
            time_range.as_ref(),
            duration_secs,
            source_filter.as_deref(),
        )
        .await
}

/// Query individual time windows for a specific effect.
#[tauri::command]
pub async fn query_effect_windows(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    effect_id: i64,
    target_name: Option<String>,
    time_range: Option<TimeRange>,
    duration_secs: f32,
    source_filter: Option<String>,
) -> Result<Vec<EffectWindow>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .query_effect_windows(
            effect_id,
            target_name.as_deref(),
            time_range.as_ref(),
            duration_secs,
            source_filter.as_deref(),
        )
        .await
}

/// Query combat log rows with pagination for virtual scrolling.
#[tauri::command]
pub async fn query_combat_log(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    offset: u64,
    limit: u64,
    source_filter: Option<String>,
    target_filter: Option<String>,
    search_filter: Option<String>,
    time_range: Option<TimeRange>,
    event_filters: Option<CombatLogFilters>,
    sort_column: Option<CombatLogSortColumn>,
    sort_direction: Option<SortDirection>,
) -> Result<Vec<CombatLogRow>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .query_combat_log(
            offset,
            limit,
            source_filter.as_deref(),
            target_filter.as_deref(),
            search_filter.as_deref(),
            time_range.as_ref(),
            event_filters.as_ref(),
            sort_column.unwrap_or_default(),
            sort_direction.unwrap_or_default(),
        )
        .await
}

/// Get total count of combat log rows for pagination.
#[tauri::command]
pub async fn query_combat_log_count(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    source_filter: Option<String>,
    target_filter: Option<String>,
    search_filter: Option<String>,
    time_range: Option<TimeRange>,
    event_filters: Option<CombatLogFilters>,
) -> Result<u64, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .query_combat_log_count(
            source_filter.as_deref(),
            target_filter.as_deref(),
            search_filter.as_deref(),
            time_range.as_ref(),
            event_filters.as_ref(),
        )
        .await
}

/// Find matching rows in combat log (for Find feature).
#[tauri::command]
pub async fn query_combat_log_find(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    find_text: String,
    source_filter: Option<String>,
    target_filter: Option<String>,
    search_filter: Option<String>,
    time_range: Option<TimeRange>,
    event_filters: Option<CombatLogFilters>,
    sort_column: Option<CombatLogSortColumn>,
    sort_direction: Option<SortDirection>,
) -> Result<Vec<CombatLogFindMatch>, String> {
    let result = handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .query_combat_log_find(
            &find_text,
            source_filter.as_deref(),
            target_filter.as_deref(),
            search_filter.as_deref(),
            time_range.as_ref(),
            event_filters.as_ref(),
            sort_column.unwrap_or_default(),
            sort_direction.unwrap_or_default(),
        )
        .await;
    if let Err(ref e) = result {
        tracing::error!("query_combat_log_find failed: {}", e);
    }
    result
}

/// Get distinct source names for combat log filter dropdown, grouped by entity type.
#[tauri::command]
pub async fn query_source_names(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
) -> Result<baras_types::GroupedEntityNames, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .query_source_names()
        .await
}

/// Get distinct target names for combat log filter dropdown, grouped by entity type.
#[tauri::command]
pub async fn query_target_names(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
) -> Result<baras_types::GroupedEntityNames, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .query_target_names()
        .await
}

/// Query player deaths in an encounter.
#[tauri::command]
pub async fn query_player_deaths(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
) -> Result<Vec<PlayerDeath>, String> {
    handle.query_player_deaths(encounter_idx).await
}

/// Query a death recap for one player death in an encounter.
#[tauri::command]
pub async fn query_death_recap(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    player_name: String,
    death_time_secs: f32,
) -> Result<baras_types::DeathRecap, String> {
    handle
        .query_death_recap(encounter_idx, player_name, death_time_secs)
        .await
}

/// Query final health state of all NPCs in an encounter.
#[tauri::command]
pub async fn query_npc_health(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    time_range: Option<TimeRange>,
) -> Result<Vec<NpcHealthRow>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .query_npc_health(time_range.as_ref())
        .await
}

/// Query damage taken summary (damage type breakdown + mitigation stats).
#[tauri::command]
pub async fn query_damage_taken_summary(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    entity_name: Option<String>,
    entity_id: Option<i64>,
    target_types: Option<Vec<String>>,
    time_range: Option<TimeRange>,
    entity_types: Option<Vec<String>>,
) -> Result<DamageTakenSummary, String> {
    let types: Option<Vec<&str>> = entity_types.as_ref().map(|v| v.iter().map(String::as_str).collect());
    let target_types = target_types.unwrap_or_default();
    let target_types: Vec<&str> = target_types.iter().map(String::as_str).collect();
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .query_damage_taken_summary(
            entity_name.as_deref(),
            entity_id,
            &target_types,
            time_range.as_ref(),
            types.as_deref(),
        )
        .await
}

/// Query rotation analysis for a player.
#[tauri::command]
pub async fn query_rotation(
    handle: State<'_, ServiceHandle>,
    encounter_idx: Option<u32>,
    source_name: String,
    anchor_ability_id: i64,
    time_range: Option<TimeRange>,
) -> Result<RotationAnalysis, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .query_rotation(&source_name, anchor_ability_id, time_range.as_ref())
        .await
}

/// Query ability usage statistics for a single player.
#[tauri::command]
pub async fn query_ability_usage(
    handle: State<'_, ServiceHandle>,
    source_name: String,
    encounter_idx: Option<u32>,
    time_range: Option<TimeRange>,
) -> Result<Vec<AbilityUsageRow>, String> {
    handle
        .register_encounter(encounter_idx)
        .await?
        .query()
        .query_ability_usage(&source_name, time_range.as_ref())
        .await
}

/// The pull to compare (an encounter of the open log, or a History row by
/// file name and start) and the pulls it may be compared with.
#[tauri::command]
pub async fn compare_candidates(
    handle: State<'_, ServiceHandle>,
    filename: Option<String>,
    start_ms: Option<i64>,
    encounter_idx: Option<u32>,
) -> Result<baras_types::CompareCandidates, String> {
    handle.compare_candidates(filename, start_ms, encounter_idx).await
}

/// Where everyone stood over both pulls.
#[tauri::command]
pub async fn compare_replay(
    handle: State<'_, ServiceHandle>,
    a: baras_types::CompareSide,
    b: baras_types::CompareSide,
) -> Result<baras_types::CompareReplay, String> {
    handle.compare_replay(a, b).await
}

/// One player of each pull over the matching window of each.
#[tauri::command]
pub async fn compare_players(
    handle: State<'_, ServiceHandle>,
    a: baras_types::CompareSide,
    b: baras_types::CompareSide,
    cut: baras_types::CompareCut,
    player_a: String,
    player_b: String,
) -> Result<baras_types::ComparePlayers, String> {
    handle.compare_players(a, b, cut, player_a, player_b).await
}

/// Both pulls' numbers over the matching window of each.
#[tauri::command]
pub async fn compare_pulls(
    handle: State<'_, ServiceHandle>,
    a: baras_types::CompareSide,
    b: baras_types::CompareSide,
    cut: baras_types::CompareCut,
) -> Result<baras_types::CompareData, String> {
    handle.compare_pulls(a, b, cut).await
}
