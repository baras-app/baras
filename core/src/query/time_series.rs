//! Time series queries: one entity's chart series and the group chart.

use super::*;

impl EncounterQuery<'_> {
    /// One entity's DPS, HPS, EHPS, DTPS, EHT and HP% over time, on one spine.
    /// The sums come from one pass: outgoing values where the entity is the
    /// source (DPS without self-damage), incoming where it is the target.
    pub async fn entity_time_series(
        &self,
        bucket_ms: i64,
        entity: Option<&str>,
        time_range: Option<&TimeRange>,
    ) -> Result<EntityTimeSeries, String> {
        let bucket_secs = (bucket_ms as f64 / 1000.0).max(1.0);
        let tr_filter = in_combat_filter(time_range);
        let (src, tgt, entity_filter) = match entity {
            Some(sel) => {
                let (src, tgt) = (entity_match_sql("source", sel), entity_match_sql("target", sel));
                let filter = format!("AND ({src} OR {tgt})");
                (src, tgt, filter)
            }
            None => ("TRUE".to_string(), "TRUE".to_string(), String::new()),
        };
        let spine = bucket_spine(bucket_secs, &tr_filter);
        let sum = |cond: &str, col: &str| format!("CAST(SUM(CASE WHEN {cond} THEN {col} END) AS DOUBLE)");
        let batches = self
            .sql(&format!(
                "WITH {spine},
                 entity_ts AS (
                     SELECT CAST(FLOOR(combat_time_secs / {bucket_secs}) * {bucket_secs} * 1000 AS BIGINT) AS bucket_start_ms,
                            {dps} AS dps, {hps} AS hps, {ehps} AS ehps, {dtps} AS dtps, {eht} AS eht
                     FROM events {tr_filter} {entity_filter}
                     GROUP BY bucket_start_ms
                 )
                 SELECT time_series.bucket_start_ms,
                        COALESCE(dps, 0), COALESCE(hps, 0), COALESCE(ehps, 0), COALESCE(dtps, 0), COALESCE(eht, 0)
                 FROM time_series
                 LEFT JOIN entity_ts ON time_series.bucket_start_ms = entity_ts.bucket_start_ms
                 ORDER BY time_series.bucket_start_ms",
                dps = sum(&format!("{src} AND source_id != target_id"), "dmg_amount"),
                hps = sum(&src, "heal_amount"),
                ehps = sum(&src, "heal_effective"),
                dtps = sum(&tgt, "dmg_amount"),
                eht = sum(&tgt, "heal_effective"),
            ))
            .await?;

        let mut out = EntityTimeSeries::default();
        for batch in &batches {
            let buckets = col_i64(batch, 0)?;
            let series = [&mut out.dps, &mut out.hps, &mut out.ehps, &mut out.dtps, &mut out.eht];
            for (idx, points) in series.into_iter().enumerate() {
                let values = col_f64(batch, idx + 1)?;
                points.extend(
                    buckets
                        .iter()
                        .zip(values)
                        .map(|(&bucket_start_ms, total_value)| TimeSeriesPoint {
                            bucket_start_ms,
                            total_value,
                        }),
                );
            }
        }
        out.hp = self.hp_over_time(bucket_ms, entity, time_range).await?;
        Ok(out)
    }

    /// Query HP% over time for an entity, taking the last HP% per bucket.
    ///
    /// Picks the last event per time bucket (by line_number) and returns
    /// hp_pct, current_hp, max_hp. Missing buckets are forward-filled with
    /// the last known value to avoid fake-zero spikes.
    async fn hp_over_time(
        &self,
        bucket_ms: i64,
        entity_name: Option<&str>,
        time_range: Option<&TimeRange>,
    ) -> Result<Vec<HpPoint>, String> {
        use datafusion::arrow::array::{Float64Array, Int32Array, Int64Array};

        let bucket_secs = (bucket_ms as f64 / 1000.0).max(1.0);
        let tr_filter = in_combat_filter(time_range);

        // Without a selector every row qualifies, matching the old COALESCE(NULL, col) = col trick
        let (src_match, tgt_match) = match entity_name {
            Some(sel) => (entity_match_sql("source", sel), entity_match_sql("target", sel)),
            None => ("TRUE".to_string(), "TRUE".to_string()),
        };
        let entity_filter = match entity_name {
            Some(_) => format!("{tr_filter} AND ({src_match} OR {tgt_match})"),
            None => tr_filter.clone(),
        };
        let spine = bucket_spine(bucket_secs, &tr_filter);

        let batches = self
            .sql(&format!(
                r#"
WITH {spine},
hp_events AS (
    SELECT
        CAST(FLOOR(combat_time_secs / {bucket_secs}) * {bucket_secs} * 1000 AS BIGINT) as bucket_start_ms,
        line_number,
        CASE
            WHEN {src_match} AND source_max_hp > 0
                THEN CAST(source_hp AS DOUBLE) * 100.0 / CAST(source_max_hp AS DOUBLE)
            WHEN {tgt_match} AND target_max_hp > 0
                THEN CAST(target_hp AS DOUBLE) * 100.0 / CAST(target_max_hp AS DOUBLE)
            ELSE NULL
        END as hp_pct,
        CASE
            WHEN {src_match} AND source_max_hp > 0
                THEN source_hp
            WHEN {tgt_match} AND target_max_hp > 0
                THEN target_hp
            ELSE NULL
        END as current_hp,
        CASE
            WHEN {src_match} AND source_max_hp > 0
                THEN source_max_hp
            WHEN {tgt_match} AND target_max_hp > 0
                THEN target_max_hp
            ELSE NULL
        END as max_hp
    FROM events
    {entity_filter}
),
ranked AS (
    SELECT
        bucket_start_ms,
        hp_pct,
        current_hp,
        max_hp,
        ROW_NUMBER() OVER (PARTITION BY bucket_start_ms ORDER BY line_number DESC) as rn
    FROM hp_events
    WHERE hp_pct IS NOT NULL
)
SELECT
    time_series.bucket_start_ms,
    ranked.hp_pct,
    ranked.current_hp,
    ranked.max_hp
FROM time_series
LEFT JOIN ranked ON time_series.bucket_start_ms = ranked.bucket_start_ms AND ranked.rn = 1
ORDER BY time_series.bucket_start_ms
            "#
            ))
            .await?;

        // Forward-fill: carry last known HP values through empty buckets
        let mut results = Vec::new();
        let mut last_pct = 100.0f64;
        let mut last_hp = 0i64;
        let mut last_max = 0i64;

        for batch in &batches {
            let buckets = col_i64(batch, 0)?;
            let pct_col = batch.column(1);
            let hp_col = batch.column(2);
            let max_col = batch.column(3);

            for (i, &bucket_start_ms) in buckets.iter().enumerate().take(batch.num_rows()) {
                if !pct_col.is_null(i) {
                    // Extract values — columns may be f64/i32/i64 depending on cast
                    if let Some(a) = pct_col.as_any().downcast_ref::<Float64Array>() {
                        last_pct = a.value(i);
                    }
                    if let Some(a) = hp_col.as_any().downcast_ref::<Int32Array>() {
                        last_hp = a.value(i) as i64;
                    } else if let Some(a) = hp_col.as_any().downcast_ref::<Int64Array>() {
                        last_hp = a.value(i);
                    }
                    if let Some(a) = max_col.as_any().downcast_ref::<Int32Array>() {
                        last_max = a.value(i) as i64;
                    } else if let Some(a) = max_col.as_any().downcast_ref::<Int64Array>() {
                        last_max = a.value(i);
                    }
                }
                results.push(HpPoint {
                    bucket_start_ms,
                    hp_pct: last_pct,
                    current_hp: last_hp,
                    max_hp: last_max,
                });
            }
        }
        Ok(results)
    }
}

impl EncounterQuery<'_> {
    /// Every player's (and companion's) metric per bucket in one pass, on a
    /// shared spine from the first to the last event in range, for the
    /// Overview's group chart. `name` keeps one player's series only.
    pub async fn group_over_time(
        &self,
        bucket_ms: i64,
        metric: GroupMetric,
        time_range: Option<&TimeRange>,
        name: Option<&str>,
    ) -> Result<GroupTimeSeries, String> {
        let bucket_secs = (bucket_ms as f64 / 1000.0).max(1.0);
        let tr_filter = time_range
            .map(|tr| format!("AND {}", tr.sql_filter()))
            .unwrap_or_default();
        let (side, value_col, extra) = match metric {
            GroupMetric::Damage => ("source", "dmg_amount", "AND source_id != target_id".to_string()),
            GroupMetric::BossDamage => (
                "source",
                "dmg_amount",
                "AND source_id != target_id AND target_is_boss".to_string(),
            ),
            GroupMetric::Healing => ("source", "heal_effective", String::new()),
            GroupMetric::HealingTaken => ("target", "heal_effective", String::new()),
            GroupMetric::DamageTaken => ("target", "dmg_amount", String::new()),
            GroupMetric::Threat => ("source", "threat", String::new()), // see floored_threat
        };

        let bounds = self
            .sql(&format!(
                "SELECT CAST(MIN(FLOOR(combat_time_secs / {bucket_secs})) AS BIGINT),
                        CAST(MAX(FLOOR(combat_time_secs / {bucket_secs})) AS BIGINT)
                 FROM events WHERE combat_time_secs IS NOT NULL {tr_filter}"
            ))
            .await?;
        let Some(b) = bounds.first().filter(|b| b.num_rows() > 0 && !b.column(0).is_null(0)) else {
            return Ok(GroupTimeSeries::default());
        };
        let (min_bucket, max_bucket) = (col_i64(b, 0)?[0], col_i64(b, 1)?[0]);
        let len = (max_bucket - min_bucket + 1).max(0) as usize;
        // On the metric's side only: the spine and the boss list stay the raid's
        let name_filter = |col: &str| {
            name.map(|n| format!("AND {col} = '{}'", sql_escape(n)))
                .unwrap_or_default()
        };

        // (player, bucket, value) rows; threat is floored per player first
        let mut rows: Vec<(String, i64, f64)> = Vec::new();
        if metric == GroupMetric::Threat {
            // Floored per player, so one player's rows floor the same alone
            let filter = format!("{tr_filter} {}", name_filter("source_name"));
            rows = self.floored_threat(bucket_secs, &filter).await?;
        } else {
            let batches = self
                .sql(&format!(
                    "SELECT {side}_name,
                            CAST(FLOOR(combat_time_secs / {bucket_secs}) AS BIGINT) AS bucket,
                            CAST(SUM({value_col}) AS DOUBLE)
                     FROM events
                     WHERE combat_time_secs IS NOT NULL {tr_filter}
                       AND {side}_entity_type IN ('Player', 'Companion') {extra} {}
                     GROUP BY {side}_name, bucket",
                    name_filter(&format!("{side}_name"))
                ))
                .await?;
            for batch in &batches {
                let (names, buckets, values) = (col_strings(batch, 0)?, col_i64(batch, 1)?, col_f64(batch, 2)?);
                rows.extend(names.into_iter().zip(buckets).zip(values).map(|((n, b), v)| (n, b, v)));
            }
        }
        // Shields count as healing, credited to their caster, as in the overview's
        // EHPS; skipped like there when the column is missing
        if metric == GroupMetric::Healing
            && let Ok(batches) = self
                .sql(&format!(
                    "WITH credits AS (
                         SELECT UNNEST(shield_credits) AS shield, combat_time_secs
                         FROM events
                         WHERE cardinality(shield_credits) > 0 AND combat_time_secs IS NOT NULL {tr_filter}
                     ),
                     entities AS (
                         SELECT source_id, MIN(source_name) AS source_name,
                                MIN(source_entity_type) AS entity_type
                         FROM events GROUP BY source_id
                     )
                     SELECT e.source_name,
                            CAST(FLOOR(c.combat_time_secs / {bucket_secs}) AS BIGINT) AS bucket,
                            CAST(SUM(CAST(c.shield['amount'] AS BIGINT)) AS DOUBLE)
                     FROM credits c
                     JOIN entities e ON CAST(c.shield['source_id'] AS BIGINT) = e.source_id
                     WHERE e.entity_type IN ('Player', 'Companion') {}
                     GROUP BY e.source_name, bucket",
                    name_filter("e.source_name")
                ))
                .await
        {
            for batch in &batches {
                let (names, buckets, values) = (col_strings(batch, 0)?, col_i64(batch, 1)?, col_f64(batch, 2)?);
                rows.extend(names.into_iter().zip(buckets).zip(values).map(|((n, b), v)| (n, b, v)));
            }
        }

        let mut series: Vec<(String, Vec<f64>)> = Vec::new();
        for (name, bucket, value) in rows {
            let Some(slot) = usize::try_from(bucket - min_bucket).ok().filter(|i| *i < len) else {
                continue;
            };
            let idx = match series.iter().position(|(n, _)| *n == name) {
                Some(i) => i,
                None => {
                    series.push((name, vec![0.0; len]));
                    series.len() - 1
                }
            };
            series[idx].1[slot] += value;
        }
        Ok(GroupTimeSeries {
            start_secs: min_bucket as f64 * bucket_secs,
            bucket_secs,
            series,
        })
    }

    /// Threat with each player's running total floored at 0, so a drop only
    /// removes what was there. Floored per player, not per target: the log
    /// books heal threat (incl. tank self-heals) on the friendly, so per-NPC
    /// totals undercount and clip the full drop of a cloak-out or threat wipe
    /// to a small dip. Returns
    /// (player, bucket, threat actually gained or lost) per event, in log order.
    pub(super) async fn floored_threat(
        &self,
        bucket_secs: f64,
        tr_filter: &str,
    ) -> Result<Vec<(String, i64, f64)>, String> {
        let batches = self
            .sql(&format!(
                "SELECT source_name,
                        CAST(FLOOR(combat_time_secs / {bucket_secs}) AS BIGINT),
                        CAST(threat AS DOUBLE)
                 FROM events
                 WHERE combat_time_secs IS NOT NULL AND threat != 0 {tr_filter}
                   AND source_entity_type IN ('Player', 'Companion')
                 ORDER BY line_number"
            ))
            .await?;
        let mut held: hashbrown::HashMap<String, f64> = hashbrown::HashMap::new();
        let mut out = Vec::new();
        for batch in &batches {
            let (names, buckets, values) = (col_strings(batch, 0)?, col_i64(batch, 1)?, col_f64(batch, 2)?);
            for ((name, bucket), value) in names.into_iter().zip(buckets).zip(values) {
                let run = held.entry_ref(name.as_str()).or_insert(0.0);
                let next = (*run + value).max(0.0);
                out.push((name, bucket, next - *run));
                *run = next;
            }
        }
        Ok(out)
    }
}

/// `WHERE` for in-combat rows, optionally inside a time range
fn in_combat_filter(time_range: Option<&TimeRange>) -> String {
    match time_range {
        Some(tr) => format!("WHERE combat_time_secs IS NOT NULL AND {}", tr.sql_filter()),
        None => "WHERE combat_time_secs IS NOT NULL".to_string(),
    }
}

/// `bounds` and `time_series` CTEs: every bucket from the first to the last
/// row matching `filter`, so empty buckets still appear
fn bucket_spine(bucket_secs: f64, filter: &str) -> String {
    format!(
        "bounds AS (
            SELECT CAST(MIN(FLOOR(combat_time_secs / {bucket_secs})) AS BIGINT) AS min_bucket,
                   CAST(MAX(FLOOR(combat_time_secs / {bucket_secs})) AS BIGINT) AS max_bucket
            FROM events {filter}
        ),
        time_series AS (
            SELECT unnest(generate_series(bounds.min_bucket, bounds.max_bucket, 1)) * {bucket_secs} * 1000 AS bucket_start_ms
            FROM bounds
        )"
    )
}
