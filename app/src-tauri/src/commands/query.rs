use baras_types::{
    AbilityBreakdown, AbilityUsageRow, BreakdownMode, CombatLogFilters, CombatLogFindMatch, CombatLogRow,
    CombatLogSortColumn, DamageTakenSummary, DataTab, EffectChartData, EffectUptimeCell, EffectWindow,
    EncounterTimeline, EntityBreakdown, EntityTimeSeries, GroupMetric, GroupTimeSeries, NpcHealthRow, PlayerDeath,
    RaidDebuffReport, RaidOverviewRow, ReplayData, RotationAnalysis, SortDirection, ThreatReport, TimeRange,
};
use tauri::State;

use crate::service::ServiceHandle;

/// fight_id None = live encounter.
#[tauri::command]
pub async fn query_breakdown(
    handle: State<'_, ServiceHandle>,
    tab: DataTab,
    fight_id: Option<u32>,
    entity_name: Option<String>,
    entity_id: Option<i64>,
    time_range: Option<TimeRange>,
    entity_types: Option<Vec<String>>,
    breakdown_mode: Option<BreakdownMode>,
    duration_secs: Option<f32>,
) -> Result<Vec<AbilityBreakdown>, String> {
    let types: Option<Vec<&str>> = entity_types.as_ref().map(|v| v.iter().map(String::as_str).collect());
    handle
        .register_encounter(fight_id)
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
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_entity_breakdown(
    handle: State<'_, ServiceHandle>,
    tab: DataTab,
    fight_id: Option<u32>,
    time_range: Option<TimeRange>,
) -> Result<Vec<EntityBreakdown>, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .breakdown_by_entity(tab, time_range.as_ref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_raid_overview(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    time_range: Option<TimeRange>,
    duration_secs: Option<f32>,
) -> Result<Vec<RaidOverviewRow>, String> {
    handle
        .query_raid_overview(fight_id, time_range, duration_secs)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_entity_time_series(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    bucket_ms: i64,
    entity: Option<String>,
    time_range: Option<TimeRange>,
) -> Result<EntityTimeSeries, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .entity_time_series(bucket_ms, entity.as_deref(), time_range.as_ref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_group_over_time(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    bucket_ms: i64,
    metric: GroupMetric,
    time_range: Option<TimeRange>,
) -> Result<GroupTimeSeries, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .group_over_time(bucket_ms, metric, time_range.as_ref(), None)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_effect_uptime_by_target(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    source: String,
    time_range: Option<TimeRange>,
    duration_secs: f32,
) -> Result<Vec<EffectUptimeCell>, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .effect_uptime_by_target(&source, time_range.as_ref(), duration_secs)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_defensive_windows(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    player: String,
    time_range: Option<TimeRange>,
    duration_secs: f32,
) -> Result<baras_types::DefensiveReport, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .defensive_windows(&player, time_range.as_ref(), duration_secs)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_replay(handle: State<'_, ServiceHandle>, fight_id: Option<u32>) -> Result<ReplayData, String> {
    handle.query_replay(fight_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_raid_debuffs(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    time_range: Option<TimeRange>,
) -> Result<RaidDebuffReport, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .raid_debuffs(time_range.as_ref())
        .await
        .map_err(|e| e.to_string())
}

/// Clipped to a range on the frontend, so a range change never re-runs it.
#[tauri::command]
pub async fn query_threat_report(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
) -> Result<ThreatReport, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .threat_report()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_encounter_timeline(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
) -> Result<EncounterTimeline, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .timeline()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_effect_uptime(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    target_name: Option<String>,
    time_range: Option<TimeRange>,
    duration_secs: f32,
    source_filter: Option<String>,
) -> Result<Vec<EffectChartData>, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .query_effect_uptime(
            target_name.as_deref(),
            time_range.as_ref(),
            duration_secs,
            source_filter.as_deref(),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_effect_windows(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    effect_id: i64,
    target_name: Option<String>,
    time_range: Option<TimeRange>,
    duration_secs: f32,
    source_filter: Option<String>,
) -> Result<Vec<EffectWindow>, String> {
    handle
        .register_encounter(fight_id)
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
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_combat_log(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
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
        .register_encounter(fight_id)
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
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_combat_log_count(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    source_filter: Option<String>,
    target_filter: Option<String>,
    search_filter: Option<String>,
    time_range: Option<TimeRange>,
    event_filters: Option<CombatLogFilters>,
) -> Result<u64, String> {
    handle
        .register_encounter(fight_id)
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
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_combat_log_find(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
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
        .register_encounter(fight_id)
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
    result.map_err(|e| {
        tracing::error!("query_combat_log_find failed: {e}");
        e.to_string()
    })
}

#[tauri::command]
pub async fn query_source_names(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
) -> Result<baras_types::GroupedEntityNames, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .query_source_names()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_target_names(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
) -> Result<baras_types::GroupedEntityNames, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .query_target_names()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_player_deaths(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
) -> Result<Vec<PlayerDeath>, String> {
    handle.query_player_deaths(fight_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_death_recap(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    player_name: String,
    death_time_secs: f32,
) -> Result<baras_types::DeathRecap, String> {
    handle
        .query_death_recap(fight_id, player_name, death_time_secs)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_npc_health(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    time_range: Option<TimeRange>,
) -> Result<Vec<NpcHealthRow>, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .query_npc_health(time_range.as_ref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_damage_taken_summary(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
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
        .register_encounter(fight_id)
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
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_rotation(
    handle: State<'_, ServiceHandle>,
    fight_id: Option<u32>,
    source_name: String,
    anchor_ability_id: i64,
    time_range: Option<TimeRange>,
) -> Result<RotationAnalysis, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .query_rotation(&source_name, anchor_ability_id, time_range.as_ref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn query_ability_usage(
    handle: State<'_, ServiceHandle>,
    source_name: String,
    fight_id: Option<u32>,
    time_range: Option<TimeRange>,
) -> Result<Vec<AbilityUsageRow>, String> {
    handle
        .register_encounter(fight_id)
        .await?
        .query()
        .query_ability_usage(&source_name, time_range.as_ref())
        .await
        .map_err(|e| e.to_string())
}

/// The pull is an encounter of the open log, or a History row by file name and start.
#[tauri::command]
pub async fn compare_candidates(
    handle: State<'_, ServiceHandle>,
    filename: Option<String>,
    start_ms: Option<i64>,
    fight_id: Option<u32>,
) -> Result<baras_types::CompareCandidates, String> {
    handle
        .compare_candidates(filename, start_ms, fight_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn compare_replay(
    handle: State<'_, ServiceHandle>,
    a: baras_types::CompareSide,
    b: baras_types::CompareSide,
) -> Result<baras_types::CompareReplay, String> {
    handle.compare_replay(a, b).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn compare_players(
    handle: State<'_, ServiceHandle>,
    a: baras_types::CompareSide,
    b: baras_types::CompareSide,
    cut: baras_types::CompareCut,
    player_a: String,
    player_b: String,
) -> Result<baras_types::ComparePlayers, String> {
    handle
        .compare_players(a, b, cut, player_a, player_b)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn compare_pulls(
    handle: State<'_, ServiceHandle>,
    a: baras_types::CompareSide,
    b: baras_types::CompareSide,
    cut: baras_types::CompareCut,
) -> Result<baras_types::CompareData, String> {
    handle.compare_pulls(a, b, cut).await.map_err(|e| e.to_string())
}
