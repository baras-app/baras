use crate::query::QueryError;
use std::collections::{HashMap, HashSet};

use super::channels::{channel_ids, classify_channels};
use super::gcd_summary::gcd_summary;
use super::off_gcd::player_off_gcd;
use super::press_times::PressTimes;
use super::*;
use baras_engine::game_data::{effect_id, is_off_gcd};

const CHANNEL_TAIL_SECS: f32 = 5.0;

struct ValueEvent {
    time_secs: f32,
    ability_id: i64,
    damage: i32,
    effective_heal: i32,
    is_crit: bool,
}

impl FightQuery<'_> {
    pub(super) async fn player_presses(
        &self,
        name: &str,
        time_filter: &str,
        pre_combat: bool,
    ) -> Result<Vec<(f32, i64, String)>, QueryError> {
        let (cte, from) = if pre_combat { (LOG_CTE, "log") } else { ("", "events") };
        let sql = format!(
            "{cte} SELECT combat_time_secs, ability_id, ability_name \
             FROM {from} WHERE effect_id = {} AND source_name = '{}' AND {time_filter} \
             ORDER BY combat_time_secs ASC, line_number ASC",
            effect_id::ABILITYACTIVATE,
            sql_escape(name),
        );
        let mut presses = Vec::new();
        for batch in &self.sql(&sql).await? {
            let (times, ids, names) = (col_f32(batch, 0)?, col_i64(batch, 1)?, col_strings(batch, 2)?);
            presses.extend(
                times
                    .into_iter()
                    .zip(ids)
                    .zip(names)
                    .map(|((t, id), name)| (t, id, name)),
            );
        }
        Ok(presses)
    }

    pub(crate) async fn query_player_abilities(
        &self,
        source_name: &str,
        time_range: Option<&TimeRange>,
    ) -> Result<Vec<(i64, String)>, QueryError> {
        let sql = format!(
            "{LOG_CTE} SELECT DISTINCT ability_id, ability_name \
             FROM log WHERE effect_id = {} AND source_name = '{}' AND {} \
             ORDER BY ability_name",
            effect_id::ABILITYACTIVATE,
            sql_escape(source_name),
            pre_combat_time_filter(time_range)
        );

        let batches = self.sql(&sql).await?;
        let mut results = Vec::new();
        for batch in &batches {
            let ids = col_i64(batch, 0)?;
            let names = col_strings(batch, 1)?;
            for (id, name) in ids.into_iter().zip(names) {
                results.push((id, name));
            }
        }
        Ok(results)
    }

    pub async fn query_rotation(
        &self,
        source_name: &str,
        anchor_ability_id: i64,
        time_range: Option<&TimeRange>,
    ) -> Result<RotationAnalysis, QueryError> {
        let abilities = self.query_player_abilities(source_name, time_range).await?;

        let escaped = sql_escape(source_name);
        let time_filter = time_range
            .map(|tr| format!(" AND {}", tr.sql_filter()))
            .unwrap_or_default();

        let events: Vec<RotationEvent> = self
            .player_presses(source_name, &pre_combat_time_filter(time_range), true)
            .await?
            .into_iter()
            .map(|(time_secs, ability_id, ability_name)| RotationEvent {
                time_secs,
                ability_id,
                ability_name,
            })
            .collect();

        let woven = player_off_gcd(&events.iter().map(|e| (e.time_secs, e.ability_id)).collect::<Vec<_>>());
        let mut slots = group_into_gcd_slots(&events, &woven);
        let presses: Vec<(f32, i64)> = slots
            .iter()
            .map(|s| (s.gcd_ability.time_secs, s.gcd_ability.ability_id))
            .collect();
        let tick_range = time_range.map(|tr| TimeRange::new(tr.start, tr.end + CHANNEL_TAIL_SECS));
        let channel_events = self
            .query_channel_events(
                source_name,
                &channel_ids(&presses),
                &pre_combat_time_filter(tick_range.as_ref()),
            )
            .await?;
        let in_combat: Vec<(f32, i64)> = presses.iter().copied().filter(|p| p.0 >= 0.0).collect();
        let times = PressTimes::measure(&in_combat);
        let gcd = times.gcd;
        for (slot, channel) in slots.iter_mut().zip(classify_channels(&presses, &channel_events, gcd)) {
            slot.channel = channel;
        }
        let activity = self.query_raid_activity(source_name, time_range).await?;
        let summary = gcd_summary(&mut slots, &activity, &times);
        let mut cycles = split_into_cycles(slots, anchor_ability_id);

        let sql = format!(
            "SELECT combat_time_secs, ability_id, damage, heal_effective, is_crit \
             FROM events WHERE source_name = '{}' \
             AND (damage > 0 OR heal_effective > 0){} \
             ORDER BY combat_time_secs ASC",
            escaped, time_filter
        );

        let batches = self.sql(&sql).await?;
        let mut value_events = Vec::new();
        for batch in &batches {
            let times = col_f32(batch, 0)?;
            let ids = col_i64(batch, 1)?;
            let dmg = col_i64(batch, 2)?;
            let heal = col_i64(batch, 3)?;
            let crits = col_bool(batch, 4)?;
            for i in 0..times.len() {
                value_events.push(ValueEvent {
                    time_secs: times[i],
                    ability_id: ids[i],
                    damage: dmg[i] as i32,
                    effective_heal: heal[i] as i32,
                    is_crit: crits[i],
                });
            }
        }

        let cast_index = build_cast_index(&cycles);

        let starts: Vec<f32> = cycles
            .iter()
            .map(|c| c.slots.first().map(|s| s.gcd_ability.time_secs).unwrap_or(0.0))
            .collect();

        // Attribute each damage/heal event to its ability's most recent cast's cycle; procs and secondary
        // effects with no cast fall back to time-range containment.
        let mut cycle_stats: Vec<(f64, f64, i64, i64)> = vec![(0.0, 0.0, 0, 0); cycles.len()];
        for evt in &value_events {
            let cycle_idx = find_cast_cycle(&cast_index, evt.ability_id, evt.time_secs)
                .or_else(|| find_cycle_by_time(&starts, evt.time_secs));
            if let Some(idx) = cycle_idx {
                let stats = &mut cycle_stats[idx];
                stats.0 += evt.damage as f64;
                stats.1 += evt.effective_heal as f64;
                if evt.damage > 0 || evt.effective_heal > 0 {
                    stats.3 += 1; // hit_count
                    if evt.is_crit {
                        stats.2 += 1; // crit_count
                    }
                }
            }
        }

        for (i, cycle) in cycles.iter_mut().enumerate() {
            let start = starts[i];
            let end = starts.get(i + 1).copied().unwrap_or_else(|| {
                cycle
                    .slots
                    .last()
                    .map(|s| s.gcd_ability.time_secs + 1.5)
                    .unwrap_or(start)
            });
            cycle.duration_secs = end - start;
            let (dmg, heal, crits, hits) = cycle_stats[i];
            cycle.total_damage = dmg;
            cycle.effective_heal = heal;
            cycle.crit_count = crits;
            cycle.hit_count = hits;
        }

        Ok(RotationAnalysis {
            cycles,
            abilities,
            summary,
        })
    }
}

/// Off-GCD abilities attach to the next on-GCD ability. `woven`: abilities this player uses off-GCD
/// beyond the data's off-GCD set.
fn group_into_gcd_slots(events: &[RotationEvent], woven: &HashSet<i64>) -> Vec<GcdSlot> {
    let mut slots = Vec::new();
    let mut pending_off_gcd = Vec::new();
    let mut prev_gcd_time: Option<f32> = None;

    for event in events {
        if is_off_gcd(event.ability_id) || woven.contains(&event.ability_id) {
            pending_off_gcd.push(event.clone());
        } else {
            let gcd_gap = prev_gcd_time.map(|t| event.time_secs - t);
            prev_gcd_time = Some(event.time_secs);
            slots.push(GcdSlot {
                gcd_ability: event.clone(),
                off_gcd: std::mem::take(&mut pending_off_gcd),
                gcd_gap,
                gap_downtime_secs: 0.0,
                channel: None,
            });
        }
    }

    if !pending_off_gcd.is_empty()
        && let Some(last) = slots.last_mut()
    {
        last.off_gcd.extend(pending_off_gcd);
    }

    slots
}

fn split_into_cycles(slots: Vec<GcdSlot>, anchor_id: i64) -> Vec<RotationCycle> {
    let mut cycles = Vec::new();
    let mut current_slots = Vec::new();
    let empty_cycle = || RotationCycle {
        slots: Vec::new(),
        duration_secs: 0.0,
        total_damage: 0.0,
        effective_heal: 0.0,
        crit_count: 0,
        hit_count: 0,
    };

    for slot in slots {
        let is_anchor =
            slot.gcd_ability.ability_id == anchor_id || slot.off_gcd.iter().any(|e| e.ability_id == anchor_id);

        if is_anchor && !current_slots.is_empty() {
            let mut cycle = empty_cycle();
            cycle.slots = std::mem::take(&mut current_slots);
            cycles.push(cycle);
        }
        current_slots.push(slot);
    }

    if !current_slots.is_empty() {
        let mut cycle = empty_cycle();
        cycle.slots = current_slots;
        cycles.push(cycle);
    }

    cycles
}

fn build_cast_index(cycles: &[RotationCycle]) -> HashMap<i64, Vec<(f32, usize)>> {
    let mut index: HashMap<i64, Vec<(f32, usize)>> = HashMap::new();
    for (cycle_idx, cycle) in cycles.iter().enumerate() {
        for slot in &cycle.slots {
            index
                .entry(slot.gcd_ability.ability_id)
                .or_default()
                .push((slot.gcd_ability.time_secs, cycle_idx));
            for weave in &slot.off_gcd {
                index
                    .entry(weave.ability_id)
                    .or_default()
                    .push((weave.time_secs, cycle_idx));
            }
        }
    }
    index
}

fn find_cast_cycle(cast_index: &HashMap<i64, Vec<(f32, usize)>>, ability_id: i64, event_time: f32) -> Option<usize> {
    let casts = cast_index.get(&ability_id)?;
    let pos = casts.partition_point(|(t, _)| *t <= event_time);
    if pos > 0 {
        Some(casts[pos - 1].1)
    } else {
        Some(casts.first()?.1)
    }
}

fn find_cycle_by_time(starts: &[f32], event_time: f32) -> Option<usize> {
    if starts.is_empty() {
        return None;
    }
    let pos = starts.partition_point(|&t| t <= event_time);
    Some(if pos > 0 { pos - 1 } else { 0 })
}
