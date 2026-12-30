//! Effect Uptime tab: every effect one source applied, per target.
//!
//! Windows are rebuilt per (effect, target instance) by `WindowBuilder`.
//! Same-named targets (adds) share a row: their windows are merged, so the
//! row reads "on at least one of them". So do the ids of one buff (`shared_buff_id`).

use crate::query::QueryError;
use std::collections::HashMap;

use super::effects::{APPLY_EFFECT, DAMAGE_EFFECT, HEAL_EFFECT, MODIFY_CHARGES, NOT_A_CASTER_MARKER, REMOVE_EFFECT};
use super::windows::{WindowBuilder, merge};
use super::*;
use baras_engine::game_data::{is_defensive_effect, shared_buff_id, unlogged_end_secs};

struct Acc {
    target_type: String,
    effect_name: String,
    ability_id: i64,
    count: i64,
    is_defensive: bool,
    windows: Vec<(f32, f32)>,
}

impl FightQuery<'_> {
    pub async fn effect_uptime_by_target(
        &self,
        source: &str,
        time_range: Option<&TimeRange>,
        duration_secs: f32,
    ) -> Result<Vec<EffectUptimeCell>, QueryError> {
        let duration = duration_secs.max(0.001);
        let (start, end) = time_range.map_or((0.0, duration), |tr| (tr.start, tr.end));
        let span = (end - start).max(0.001);
        let source_match = entity_match_sql("source", source);

        let batches = self
            .sql(&format!(
                "SELECT target_name, target_entity_type, target_id, effect_id, effect_name,
                        ability_id, effect_type_id, CAST(COALESCE(combat_time_secs, 0.0) AS REAL)
                 FROM events
                 WHERE effect_type_id IN ({APPLY_EFFECT}, {MODIFY_CHARGES}, {REMOVE_EFFECT})
                   AND effect_id NOT IN ({DAMAGE_EFFECT}, {HEAL_EFFECT})
                   AND {NOT_A_CASTER_MARKER}
                   AND {source_match}
                 ORDER BY line_number"
            ))
            .await?;

        let deaths = self.npc_deaths().await?;
        let unlogged_end = |(effect, at): (i64, f32), target: i64| {
            unlogged_end_secs(effect).map(|secs| (at + secs).min(deaths.after(target, at)))
        };

        let mut builder = WindowBuilder::new();
        // Instance → the id applied last and when it was last applied or changed
        let mut latest: HashMap<(i64, i64), (i64, f32)> = HashMap::new();
        // Instance → its row key, to close windows still open at the end
        let mut row_of: HashMap<(i64, i64), (String, i64)> = HashMap::new();
        let mut rows: HashMap<(String, i64), Acc> = HashMap::new();

        for batch in &batches {
            let target_names = col_strings(batch, 0)?;
            let target_types = col_strings(batch, 1)?;
            let target_ids = col_i64(batch, 2)?;
            let effect_ids = col_i64(batch, 3)?;
            let effect_names = col_strings(batch, 4)?;
            let ability_ids = col_i64(batch, 5)?;
            let kinds = col_i64(batch, 6)?;
            let times = col_f32(batch, 7)?;

            for i in 0..batch.num_rows() {
                let (effect_id, t) = (effect_ids[i], times[i]);
                let shared_id = shared_buff_id(effect_id);
                let inst = (shared_id, target_ids[i]);
                if kinds[i] == MODIFY_CHARGES {
                    if let Some((_, at)) = latest.get_mut(&inst)
                        && unlogged_end((effect_id, *at), inst.1).is_none_or(|end| t <= end)
                    {
                        *at = t;
                    }
                    continue;
                }
                let key = (target_names[i].clone(), shared_id);
                let acc = rows.entry(key.clone()).or_insert_with(|| Acc {
                    target_type: target_types[i].clone(),
                    effect_name: effect_names[i].clone(),
                    ability_id: 0,
                    count: 0,
                    is_defensive: false,
                    windows: Vec::new(),
                });
                row_of.insert(inst, key);
                acc.is_defensive |= is_defensive_effect(effect_id);
                let last = latest.get(&inst).copied();
                // Some logs do have the end: then it is the next line
                let is_logged_end = kinds[i] == REMOVE_EFFECT && last.is_some_and(|(id, _)| id == effect_id);
                if !is_logged_end
                    && let Some(end) = last.and_then(|last| unlogged_end(last, inst.1))
                    && end < t
                    && let Some(window) = builder.remove(inst, end)
                {
                    acc.windows.push(window);
                }
                if kinds[i] == APPLY_EFFECT {
                    if acc.ability_id == 0 {
                        acc.ability_id = ability_ids[i];
                    }
                    if t >= start && t <= end {
                        acc.count += 1;
                    }
                    builder.apply(inst, t);
                    latest.insert(inst, (effect_id, t));
                } else if last.is_none_or(|(id, _)| id == effect_id)
                    && let Some(window) = builder.remove(inst, t)
                {
                    acc.windows.push(window);
                }
            }
        }
        for (&inst, &last) in &latest {
            if let Some(end) = unlogged_end(last, inst.1).filter(|end| *end < duration)
                && let Some(acc) = row_of.get(&inst).and_then(|k| rows.get_mut(k))
                && let Some(window) = builder.remove(inst, end)
            {
                acc.windows.push(window);
            }
        }
        for (inst, window) in builder.finish(duration) {
            if let Some(acc) = row_of.get(&inst).and_then(|k| rows.get_mut(k)) {
                acc.windows.push(window);
            }
        }

        let mut out: Vec<EffectUptimeCell> = rows
            .into_iter()
            .filter_map(|((target_name, effect_id), mut acc)| {
                let windows = merge(&mut acc.windows, start, end);
                let covered: f32 = windows.iter().map(|(a, b)| b - a).sum();
                (covered > 0.0).then(|| EffectUptimeCell {
                    target_name,
                    target_type: acc.target_type,
                    effect_id,
                    effect_name: acc.effect_name,
                    ability_id: acc.ability_id,
                    count: acc.count,
                    uptime_pct: (covered * 100.0 / span).min(100.0),
                    windows,
                    is_defensive: acc.is_defensive,
                })
            })
            .collect();
        out.sort_by(|a, b| {
            b.uptime_pct
                .total_cmp(&a.uptime_pct)
                .then_with(|| a.effect_name.cmp(&b.effect_name))
                .then_with(|| (a.effect_id, &a.target_name).cmp(&(b.effect_id, &b.target_name)))
        });
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::FightRecorder;
    use baras_engine::Engine;
    use baras_engine::log::Log;

    const HEAD: &str = "[@Ann#1|(1.00,2.00,3.00,4.00)|(100/100)]";

    fn record(log: String) -> FightRecorder {
        let mut engine = Engine::new();
        let mut recorder = FightRecorder::new(0, None);
        for event in Log::from_bytes(log)
            .on_date("2026-12-30".parse().unwrap())
            .events()
            .unwrap()
        {
            let step = engine.push(event.unwrap());
            recorder.record(&engine, &step);
        }
        recorder
    }

    #[tokio::test]
    async fn charts_keep_a_buff_reapplied_right_before_the_pull() {
        let line = |time: &str, kind: &str| format!("[{time}] {HEAD} [=] [Ward {{5}}] [{kind}: Ward {{6}}]");
        let (apply, remove) = ("ApplyEffect {836045448945477}", "RemoveEffect {836045448945478}");
        let log = [
            line("19:59:50.000", remove),
            line("19:59:55.000", apply),
            format!("[20:00:00.000] {HEAD} [] [] [Event {{836045448945472}}: EnterCombat {{836045448945489}}]"),
            line("20:00:20.000", remove),
        ]
        .join("\n");
        let recorder = record(log);
        let context = QueryContext::new();
        let guard = context.register_live_rows(recorder.live()).await.unwrap();
        let q = guard.query();
        let charts = q
            .query_effect_uptime(Some("Ann"), None, 100.0, Some("self"))
            .await
            .unwrap();
        assert_eq!((charts.len(), charts[0].uptime_pct), (1, 20.0));
    }

    #[tokio::test]
    async fn a_buff_two_abilities_give_is_one_row_that_ends_without_a_removal() {
        let (slash, conduit) = ("Voltaic Slash {975584641417216}", "Saber Conduit {808626377719808}");
        let (by_slash, by_conduit) = ("Voltage {975584641417477}", "Voltage {808626377720080}");
        let apply = "ApplyEffect {836045448945477}";
        let log = [
            format!("[20:00:00.000] {HEAD} [] [] [Event {{836045448945472}}: EnterCombat {{836045448945489}}]"),
            format!("[20:00:10.000] {HEAD} [=] [{conduit}] [{apply}: {by_conduit}] (1 charges {{836045448953667}})"),
            format!("[20:00:20.000] {HEAD} [=] [{slash}] [{apply}: {by_slash}] (1 charges {{836045448953667}})"),
            format!("[20:00:30.000] {HEAD} [=] [{slash}] [RemoveEffect {{836045448945478}}: {by_slash}]"),
            format!("[20:00:40.000] {HEAD} [=] [{conduit}] [{apply}: {by_conduit}] (1 charges {{836045448953667}})"),
        ]
        .join("\n");
        let recorder = record(log);
        let context = QueryContext::new();
        let guard = context.register_live_rows(recorder.live()).await.unwrap();
        let q = guard.query();

        let rows = q.effect_uptime_by_target("Ann", None, 100.0).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].windows, [(10.0, 30.0), (40.0, 55.0)]);
        let charts = q
            .query_effect_uptime(Some("Ann"), None, 100.0, Some("self"))
            .await
            .unwrap();
        assert_eq!((charts.len(), charts[0].uptime_pct), (1, 35.0));
    }
}
