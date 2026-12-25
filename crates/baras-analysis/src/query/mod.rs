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
mod error;
mod gcd;
mod gcd_summary;
mod live_snapshot;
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

#[cfg(test)]
mod every_query_tests;

pub use death_verdict::RecapFight;
pub use error::QueryError;
pub use live_snapshot::LiveSnapshot;

use std::path::Path;
use std::sync::Arc;

use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::MemTable;
use datafusion::prelude::*;

use crate::storage::{FightFile, FightRows};
use baras_engine::fight::summary::FinishedFight;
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
               MIN(source_npc_id) AS npc_id \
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
    Live { buffer_id: u64, rows: usize },
}

struct QueryContextState {
    ctx: SessionContext,
    current_source: RegisteredSource,
    fight: Option<FinishedFight>,
}

/// A different parquet file gets a fresh SessionContext (clears DataFusion caches); live data shares the sealed
/// chunks and copies only the open one.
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
                fight: None,
            }),
        }
    }

    /// A file that a `FightRows` wrote
    pub async fn register_parquet(&self, path: &Path) -> Result<QueryContextGuard<'_>, QueryError> {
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

        let file = FightFile::open(path)?;
        // Fresh context: cached plans and statistics would otherwise accumulate
        let ctx = create_session_context();
        ctx.register_parquet("events", path.to_string_lossy().as_ref(), ParquetReadOptions::default())
            .await?;

        *state = QueryContextState {
            ctx,
            current_source: RegisteredSource::Parquet(file.path),
            fight: file.fight,
        };
        Ok(QueryContextGuard {
            guard: state.downgrade(),
        })
    }

    pub async fn register_live_rows(&self, rows: impl Into<LiveSnapshot>) -> Result<QueryContextGuard<'_>, QueryError> {
        let live = rows.into();
        let source = RegisteredSource::Live {
            buffer_id: live.buffer_id,
            rows: live.batches.iter().map(RecordBatch::num_rows).sum(),
        };
        self.register_batches(source, live.batches, None).await
    }

    /// For a fight whose file is not written yet
    pub async fn register_fight(&self, rows: &FightRows) -> Result<QueryContextGuard<'_>, QueryError> {
        self.register_batches(RegisteredSource::None, rows.batches.clone(), rows.fight.clone())
            .await
    }

    /// `None` as the source: registered anew by every query
    async fn register_batches(
        &self,
        source: RegisteredSource,
        batches: Vec<RecordBatch>,
        fight: Option<FinishedFight>,
    ) -> Result<QueryContextGuard<'_>, QueryError> {
        let schema = batches.first().ok_or(QueryError::Empty)?.schema();
        let mut state = self.state.write().await;
        if source != RegisteredSource::None && state.current_source == source {
            return Ok(QueryContextGuard {
                guard: state.downgrade(),
            });
        }

        let _ = state.ctx.deregister_table("events");
        let mem_table = MemTable::try_new(schema, vec![batches])?;
        state.ctx.register_table("events", Arc::new(mem_table))?;

        state.current_source = source;
        state.fight = fight;
        Ok(QueryContextGuard {
            guard: state.downgrade(),
        })
    }

    pub async fn clear(&self) {
        let mut state = self.state.write().await;
        state.ctx = create_session_context();
        state.current_source = RegisteredSource::None;
        state.fight = None;
    }
}

pub struct QueryContextGuard<'a> {
    guard: tokio::sync::RwLockReadGuard<'a, QueryContextState>,
}

impl QueryContextGuard<'_> {
    pub fn query(&self) -> FightQuery<'_> {
        FightQuery { ctx: &self.guard.ctx }
    }

    /// Of the fight that is asked about. None while it goes on, and for one that was no real fight
    pub fn fight(&self) -> Option<&FinishedFight> {
        self.guard.fight.as_ref()
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Query Executor
// ─────────────────────────────────────────────────────────────────────────────

pub struct FightQuery<'a> {
    ctx: &'a SessionContext,
}

impl FightQuery<'_> {
    async fn sql(&self, query: &str) -> Result<Vec<RecordBatch>, QueryError> {
        let result = match self.ctx.sql(query).await {
            Ok(df) => df.collect().await,
            Err(e) => {
                let msg = e.to_string();
                // Missing table (startup, empty encounters) -> empty results
                if msg.contains("not found") || msg.contains("does not exist") {
                    return Ok(vec![]);
                }
                Err(e)
            }
        };
        // Here because some callers go on without the answer
        result.map_err(|e| {
            if cfg!(test) {
                panic!("{e}\n{query}");
            }
            tracing::error!(error = %e, "Query failed");
            e.into()
        })
    }
}
