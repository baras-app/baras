mod breakdown;
mod channels;
mod column_helpers;
mod combat_log;
mod compare;
mod death_recap;
mod death_verdict;
mod defensive_windows;
mod effects;
mod enemies;
mod gcd;
mod gcd_summary;
mod off_gcd;
mod overview;
mod pre_combat;
mod press_times;
mod raid_debuffs;
mod recap_defensives;
mod replay;
mod replay_spans;
mod rotation;
mod search_parser;
mod threat;
mod time_series;
mod timeline;
mod uptime;
mod usage;
mod windows;

pub use death_verdict::RecapPull;

use std::path::Path;
use std::sync::Arc;

use datafusion::arrow::compute::concat_batches;
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::prelude::*;

use crate::storage::EncounterWriter;
use column_helpers::*;
use pre_combat::*;

pub use baras_types::{
    AbilityBreakdown, AbilityUsageRow, BreakdownMode, CombatLogFilters, CombatLogFindMatch, CombatLogRow,
    CombatLogSortColumn, DamageTakenSummary, DataTab, DeathRecap, DeathRecapDamageRow, DeathRecapDamageSource,
    DeathRecapDefensive, DeathRecapEffect, DeathRecapEvent, DeathRecapEventKind, DeathRecapHealRow,
    DeathRecapHealSource, DeathRecapHpPoint, DeathRecapKillingBlow, EffectChartData, EffectUptimeCell, EffectWindow,
    EncounterTimeline, EntityBreakdown, EntityTimeSeries, GcdSlot, GroupMetric, GroupTimeSeries, GroupedEntityNames,
    HpPoint, NpcHealthRow, PhaseSegment, PlayerDeath, RaidDebuffReport, RaidOverviewRow, ReplayData, RotationAnalysis,
    RotationCycle, RotationEvent, SortDirection, StuckVerdict, ThreatReport, TimeRange, TimeSeriesPoint,
};

fn sql_escape(s: &str) -> String {
    s.replace('\'', "''")
}

fn sql_in_list(values: &[&str]) -> String {
    values
        .iter()
        .map(|v| format!("'{}'", sql_escape(v)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn entity_match_sql(prefix: &str, selector: &str) -> String {
    match selector.strip_prefix("id:").and_then(|v| v.trim().parse::<i64>().ok()) {
        Some(id) => format!("{prefix}_id = {id}"),
        None => format!("{prefix}_name = '{}'", sql_escape(selector)),
    }
}

const ENTITIES_CTE: &str = "entities AS (\
        SELECT source_id, MIN(source_name) AS source_name, MIN(source_entity_type) AS entity_type, \
               MIN(source_class_id) AS class_id \
        FROM events WHERE source_name != '' GROUP BY source_id)";

fn shield_credits_sql(cols: &str, filter: &str) -> String {
    format!("SELECT UNNEST(shield_credits) AS shield{cols} FROM events WHERE cardinality(shield_credits) > 0 {filter}")
}

// ─────────────────────────────────────────────────────────────────────────────
// Query Context (shared across queries to avoid repeated allocation)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
enum RegisteredSource {
    None,
    Parquet(std::path::PathBuf),
    Live,
}

struct LiveSnapshot {
    buffer_id: u64,
    rows: usize,
    batches: Vec<RecordBatch>,
}

/// Each live registration appends one small batch; past this many they are merged so long fights don't
/// degrade scans.
const MAX_LIVE_BATCHES: usize = 64;

struct QueryContextState {
    ctx: SessionContext,
    current_source: RegisteredSource,
    live: Option<LiveSnapshot>,
}

/// A different parquet file gets a fresh SessionContext (clears DataFusion caches); live data converts
/// only rows added since the last query.
pub struct QueryContext {
    state: tokio::sync::RwLock<QueryContextState>,
}

impl Default for QueryContext {
    fn default() -> Self {
        Self::new()
    }
}

fn create_session_context() -> SessionContext {
    let config = SessionConfig::new()
        .with_target_partitions(1) // Encounters are a few thousand rows; splitting them only adds overhead
        .with_batch_size(4096); // Default is 8192
    SessionContext::new_with_config(config)
}

impl QueryContext {
    pub fn new() -> Self {
        Self {
            state: tokio::sync::RwLock::new(QueryContextState {
                ctx: create_session_context(),
                current_source: RegisteredSource::None,
                live: None,
            }),
        }
    }

    pub async fn register_parquet(&self, path: &Path) -> Result<QueryContextGuard<'_>, String> {
        {
            let state = self.state.read().await;
            if let RegisteredSource::Parquet(ref registered_path) = state.current_source
                && registered_path == path
            {
                return Ok(QueryContextGuard { guard: state });
            }
        }

        let mut state = self.state.write().await;

        if let RegisteredSource::Parquet(ref registered_path) = state.current_source
            && registered_path == path
        {
            return Ok(QueryContextGuard {
                guard: state.downgrade(),
            });
        }

        // Fresh context: cached plans and statistics would otherwise accumulate
        state.ctx = create_session_context();
        state.live = None;

        state
            .ctx
            .register_parquet("events", path.to_string_lossy().as_ref(), ParquetReadOptions::default())
            .await
            .map_err(|e| e.to_string())?;

        state.current_source = RegisteredSource::Parquet(path.to_path_buf());
        Ok(QueryContextGuard {
            guard: state.downgrade(),
        })
    }

    pub async fn register_live(&self, writer: &EncounterWriter) -> Result<QueryContextGuard<'_>, String> {
        let mut state = self.state.write().await;
        Self::refresh_live(&mut state, writer)?;
        Ok(QueryContextGuard {
            guard: state.downgrade(),
        })
    }

    fn refresh_live(state: &mut QueryContextState, writer: &EncounterWriter) -> Result<(), String> {
        if state
            .live
            .as_ref()
            .is_some_and(|live| live.buffer_id != writer.buffer_id() || live.rows > writer.len())
        {
            state.live = None;
        }
        let live = state.live.get_or_insert_with(|| LiveSnapshot {
            buffer_id: writer.buffer_id(),
            rows: 0,
            batches: Vec::new(),
        });

        match writer.batch_from(live.rows) {
            Some(batch) => {
                live.rows = writer.len();
                live.batches.push(batch);
            }
            None if live.batches.is_empty() => return Err("Live buffer is empty".into()),
            None if state.current_source == RegisteredSource::Live => return Ok(()),
            None => {}
        }

        let schema = live.batches[0].schema();
        if live.batches.len() > MAX_LIVE_BATCHES {
            let merged = concat_batches(&schema, &live.batches).map_err(|e| e.to_string())?;
            live.batches = vec![merged];
        }

        let _ = state.ctx.deregister_table("events");
        let mem_table = MemTable::try_new(schema, vec![live.batches.clone()]).map_err(|e| e.to_string())?;
        state
            .ctx
            .register_table("events", Arc::new(mem_table))
            .map_err(|e| e.to_string())?;

        state.current_source = RegisteredSource::Live;
        Ok(())
    }

    pub async fn clear(&self) {
        let mut state = self.state.write().await;
        state.ctx = create_session_context();
        state.current_source = RegisteredSource::None;
        state.live = None;
    }
}

pub struct QueryContextGuard<'a> {
    guard: tokio::sync::RwLockReadGuard<'a, QueryContextState>,
}

impl QueryContextGuard<'_> {
    pub fn query(&self) -> EncounterQuery<'_> {
        EncounterQuery { ctx: &self.guard.ctx }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Query Executor
// ─────────────────────────────────────────────────────────────────────────────

pub struct EncounterQuery<'a> {
    ctx: &'a SessionContext,
}

impl EncounterQuery<'_> {
    async fn has_column(&self, name: &str) -> bool {
        match self.ctx.table("events").await {
            Ok(df) => df.schema().field_with_unqualified_name(name).is_ok(),
            Err(_) => false,
        }
    }

    async fn sql(&self, query: &str) -> Result<Vec<RecordBatch>, String> {
        match self.ctx.sql(query).await {
            Ok(df) => df.collect().await.map_err(|e| e.to_string()),
            Err(e) => {
                let msg = e.to_string();
                // Missing table (startup, empty encounters) or missing field (older parquet) -> empty results
                if msg.contains("not found") || msg.contains("does not exist") || msg.contains("No field named") {
                    Ok(vec![])
                } else {
                    Err(msg)
                }
            }
        }
    }
}
