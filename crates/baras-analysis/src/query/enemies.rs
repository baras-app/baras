//! Enemy instances the group fought, shared by the Raid Debuffs and Aggro tabs.

use crate::query::QueryError;
use std::collections::HashMap;

use super::effects::REMOVE_EFFECT;
use super::*;
use baras_engine::game_data::effect_id;

pub(super) const FROM_GROUP: &str = "source_entity_type IN ('Player', 'Companion') AND target_entity_type = 'Npc'";

pub(super) struct EnemyInstance {
    pub id: i64,
    /// Its name, numbered by first appearance ("Name #2") when several
    /// instances share it
    pub label: String,
    pub is_boss: bool,
    pub first: f32,
    pub last: f32,
}

impl FightQuery<'_> {
    /// NPC classes the parse marked as bosses (see `storage::target_is_boss`)
    pub(super) async fn boss_class_ids(&self) -> Result<std::collections::HashSet<i64>, QueryError> {
        let mut ids = std::collections::HashSet::new();
        for batch in &self
            .sql("SELECT DISTINCT target_npc_id FROM events WHERE target_is_boss")
            .await?
        {
            ids.extend(col_i64(batch, 0)?);
        }
        Ok(ids)
    }

    /// Every enemy instance the group damaged, by first appearance. An
    /// instance logged under several names or classes stays one instance.
    pub(super) async fn enemy_instances(&self) -> Result<Vec<EnemyInstance>, QueryError> {
        let batches = self
            .sql(&format!(
                "SELECT target_id, target_name, bool_or(target_is_boss),
                        CAST(MIN(combat_time_secs) AS REAL), CAST(MAX(combat_time_secs) AS REAL),
                        CAST(COALESCE(SUM(damage), 0) AS DOUBLE)
                 FROM events
                 WHERE {FROM_GROUP} AND combat_time_secs >= 0
                   AND effect_id NOT IN ({}, {}) AND effect_type_id != {REMOVE_EFFECT}
                 GROUP BY target_id, target_name
                 ORDER BY MIN(line_number)",
                effect_id::TARGETSET,
                effect_id::TARGETCLEARED,
            ))
            .await?;
        // id → (instance, damage taken)
        let mut by_id: HashMap<i64, (EnemyInstance, f64)> = HashMap::new();
        for batch in &batches {
            let (ids, names, bosses) = (col_i64(batch, 0)?, col_strings(batch, 1)?, col_bool(batch, 2)?);
            let (first, last, dmg) = (col_f32(batch, 3)?, col_f32(batch, 4)?, col_f64(batch, 5)?);
            for (i, name) in names.into_iter().enumerate() {
                let (e, total) = by_id.entry(ids[i]).or_insert_with(|| {
                    let e = EnemyInstance {
                        id: ids[i],
                        label: name.clone(),
                        is_boss: false,
                        first: first[i],
                        last: last[i],
                    };
                    (e, 0.0)
                });
                // The name it first appeared under
                if first[i] < e.first {
                    e.label = name;
                }
                e.is_boss |= bosses[i];
                e.first = e.first.min(first[i]);
                e.last = e.last.max(last[i]);
                *total += dmg[i];
            }
        }
        let mut out: Vec<EnemyInstance> = by_id.into_values().filter(|e| e.1 > 0.0).map(|e| e.0).collect();
        // Adds often appear at the same instant: the id keeps their numbers the same in every query
        out.sort_by(|a, b| a.first.total_cmp(&b.first).then(a.id.cmp(&b.id)));

        let mut count: HashMap<String, u32> = HashMap::new();
        for e in &out {
            *count.entry(e.label.clone()).or_default() += 1;
        }
        let mut numbered: HashMap<String, u32> = HashMap::new();
        for e in &mut out {
            if count[&e.label] > 1 {
                let n = numbered.entry(e.label.clone()).or_default();
                *n += 1;
                e.label = format!("{} #{n}", e.label);
            }
        }
        Ok(out)
    }
}
