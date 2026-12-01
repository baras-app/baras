//! Damage Taken → Defensives: what landed on a player while their own
//! defensives were up.
//!
//! Each moment of the fight belongs to exactly one bucket: the set of the
//! player's self-applied defensives active then (the empty set is the
//! baseline), so overlapping cooldowns never count a hit twice.
//!
//! Bounded to combat: incoming events need a combat time, and grace events
//! after the exit (their combat time is capped at the end) are cut by their
//! log timestamp. A defensive applied after the exit opens at the end and so
//! adds no time.

use std::collections::HashMap;

use baras_types::{DefenseCounts, DefensiveAbilityRow, DefensiveBucket, DefensiveReport, DefensiveUse};

use super::effects::{APPLY_EFFECT, DAMAGE_EFFECT, REMOVE_EFFECT};
use super::windows::{WindowBuilder, merge};
use super::*;
use crate::game_data::{ATTACK_TYPES, defense_type, is_defensive_effect};

/// Bits in the active-set mask; a player never has more defensives than this
const MAX_DEFENSIVES: usize = 32;

/// One incoming damage attempt on the player
struct Incoming {
    t: f32,
    ability_id: i64,
    defense: i64,
    amount: f64,
    absorbed: f64,
}

#[derive(Default)]
struct BucketAcc {
    secs: f32,
    total: DefenseCounts,
    melee_ranged: DefenseCounts,
    force_tech: DefenseCounts,
    abilities: HashMap<i64, DefenseCounts>,
}

impl EncounterQuery<'_> {
    pub async fn defensive_windows(
        &self,
        player: &str,
        time_range: Option<&TimeRange>,
        duration_secs: f32,
    ) -> Result<DefensiveReport, String> {
        let duration = duration_secs.max(0.001);
        let (start, end) = time_range.map_or((0.0, duration), |tr| (tr.start, tr.end.min(duration)));
        let name = sql_escape(player);

        // ─── The player's own defensive windows ─────────────────────────────
        let batches = self
            .sql(&format!(
                "SELECT effect_id, effect_name, ability_id, effect_type_id,
                        CAST(COALESCE(combat_time_secs, 0.0) AS REAL)
                 FROM events
                 WHERE effect_type_id IN ({APPLY_EFFECT}, {REMOVE_EFFECT})
                   AND source_name = '{name}' AND target_name = '{name}'
                 ORDER BY line_number"
            ))
            .await?;
        let mut defensives: Vec<DefensiveUse> = Vec::new();
        let mut windows: Vec<Vec<(f32, f32)>> = Vec::new();
        let mut builder = WindowBuilder::new();
        for batch in &batches {
            let (effect_ids, effect_names) = (col_i64(batch, 0)?, col_strings(batch, 1)?);
            let (ability_ids, kinds, times) = (col_i64(batch, 2)?, col_i64(batch, 3)?, col_f32(batch, 4)?);
            for i in 0..batch.num_rows() {
                if !is_defensive_effect(effect_ids[i]) {
                    continue;
                }
                let idx = match defensives.iter().position(|d| d.effect_id == effect_ids[i]) {
                    Some(idx) => idx,
                    None if defensives.len() < MAX_DEFENSIVES => {
                        defensives.push(DefensiveUse {
                            effect_id: effect_ids[i],
                            ability_id: ability_ids[i],
                            name: effect_names[i].clone(),
                            uses: 0,
                            secs: 0.0,
                        });
                        windows.push(Vec::new());
                        defensives.len() - 1
                    }
                    None => continue,
                };
                let t = times[i];
                if kinds[i] == APPLY_EFFECT {
                    if t >= start && t < end {
                        defensives[idx].uses += 1;
                    }
                    builder.apply(idx, t);
                } else if let Some(window) = builder.remove(idx, t) {
                    windows[idx].push(window);
                }
            }
        }
        for (idx, window) in builder.finish(duration) {
            windows[idx].push(window);
        }
        for (d, w) in defensives.iter_mut().zip(windows.iter_mut()) {
            *w = merge(w, start, end);
            d.secs = w.iter().map(|(a, b)| b - a).sum();
        }

        // ─── Incoming attempts, cut at the real combat exit ─────────────────
        let cutoff_ms = self.combat_exit_ms(duration).await?;
        let batches = self
            .sql(&format!(
                "SELECT CAST(combat_time_secs AS REAL), timestamp, ability_id, ability_name,
                        COALESCE(defense_type_id, 0), CAST(COALESCE(dmg_amount, 0) AS DOUBLE),
                        CAST(COALESCE(dmg_absorbed, 0) AS DOUBLE)
                 FROM events
                 WHERE effect_id = {DAMAGE_EFFECT} AND target_name = '{name}' AND source_id <> target_id
                   AND combat_time_secs >= {start} AND combat_time_secs <= {end}
                 ORDER BY line_number"
            ))
            .await?;
        let mut events = Vec::new();
        let mut ability_names: HashMap<i64, String> = HashMap::new();
        // Same-named abilities (an NPC's variants, or two NPCs' copies) share a
        // row under the first ID seen
        let mut id_of_name: HashMap<String, i64> = HashMap::new();
        for batch in &batches {
            let (times, stamps, ability_ids) = (col_f32(batch, 0)?, col_timestamp_ms(batch, 1)?, col_i64(batch, 2)?);
            let (names, defenses) = (col_strings(batch, 3)?, col_i64(batch, 4)?);
            let (amounts, absorbed) = (col_f64(batch, 5)?, col_f64(batch, 6)?);
            for i in 0..batch.num_rows() {
                if cutoff_ms.is_some_and(|c| stamps[i] > c) {
                    continue;
                }
                let ability_id = match id_of_name.get(&names[i]) {
                    Some(&id) => id,
                    None if names[i].is_empty() => ability_ids[i],
                    None => {
                        id_of_name.insert(names[i].clone(), ability_ids[i]);
                        ability_names.insert(ability_ids[i], names[i].clone());
                        ability_ids[i]
                    }
                };
                events.push(Incoming {
                    t: times[i],
                    ability_id,
                    defense: defenses[i],
                    amount: amounts[i],
                    absorbed: absorbed[i],
                });
            }
        }

        let buckets = bucketize(&windows, &mut events, start, end)
            .into_iter()
            .map(|(mask, acc)| {
                let mut abilities: Vec<DefensiveAbilityRow> = acc
                    .abilities
                    .into_iter()
                    .map(|(ability_id, counts)| DefensiveAbilityRow {
                        ability_id,
                        ability_name: ability_names.get(&ability_id).cloned().unwrap_or_default(),
                        attack_type: ATTACK_TYPES.get(&ability_id).copied().unwrap_or_default().to_string(),
                        counts,
                    })
                    .collect();
                abilities.sort_by(|a, b| b.counts.damage.total_cmp(&a.counts.damage));
                DefensiveBucket {
                    effect_ids: (0..defensives.len())
                        .filter(|i| mask & (1 << i) != 0)
                        .map(|i| defensives[i].effect_id)
                        .collect(),
                    secs: acc.secs,
                    total: acc.total,
                    melee_ranged: acc.melee_ranged,
                    force_tech: acc.force_tech,
                    abilities,
                }
            })
            .collect();
        defensives.retain(|d| d.secs > 0.0);
        Ok(DefensiveReport { defensives, buckets })
    }

    /// Log timestamp (ms) of the combat exit: grace events after it carry a
    /// combat time capped at the end, so only their timestamp tells them apart
    async fn combat_exit_ms(&self, duration: f32) -> Result<Option<i64>, String> {
        let batches = self
            .sql(&format!(
                "SELECT timestamp, CAST(combat_time_secs AS REAL) FROM events
                 WHERE combat_time_secs IS NOT NULL AND combat_time_secs < {duration}
                 LIMIT 1"
            ))
            .await?;
        let Some(batch) = batches.iter().find(|b| b.num_rows() > 0) else {
            return Ok(None);
        };
        let (ts, t) = (col_timestamp_ms(batch, 0)?[0], col_f32(batch, 1)?[0]);
        Ok(Some(
            ts - (t * 1000.0).round() as i64 + (duration * 1000.0).round() as i64,
        ))
    }
}

/// Assign each event to the set of defensives active at its time (a window
/// covers [from, to)) and add up each set's time. `windows` are merged per
/// defensive and clipped to [start, end]. Baseline first, then by time.
fn bucketize(windows: &[Vec<(f32, f32)>], events: &mut [Incoming], start: f32, end: f32) -> Vec<(u32, BucketAcc)> {
    // (time, bit, opens); closes sort before opens at the same time
    let mut edges: Vec<(f32, u32, bool)> = windows
        .iter()
        .enumerate()
        .flat_map(|(i, w)| {
            w.iter()
                .flat_map(move |&(a, b)| [(a, 1 << i, true), (b, 1 << i, false)])
        })
        .collect();
    edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    events.sort_by(|a, b| a.t.total_cmp(&b.t));

    let mut buckets: HashMap<u32, BucketAcc> = HashMap::new();
    buckets.entry(0).or_default();
    let (mut mask, mut since, mut next) = (0u32, start, 0);
    let mut advance = |to: f32, mask: &mut u32, since: &mut f32, buckets: &mut HashMap<u32, BucketAcc>| {
        while let Some(&(t, bit, opens)) = edges.get(next)
            && t <= to
        {
            buckets.entry(*mask).or_default().secs += t - *since;
            *since = t;
            *mask = if opens { *mask | bit } else { *mask & !bit };
            next += 1;
        }
    };

    for e in events.iter() {
        advance(e.t, &mut mask, &mut since, &mut buckets);
        let acc = buckets.entry(mask).or_default();
        let counts = [
            Some(&mut acc.total),
            match ATTACK_TYPES.get(&e.ability_id).copied() {
                Some("Melee" | "Ranged") => Some(&mut acc.melee_ranged),
                Some("Force" | "Tech") => Some(&mut acc.force_tech),
                _ => None,
            },
        ];
        for c in counts.into_iter().flatten() {
            record(c, e);
        }
        record(acc.abilities.entry(e.ability_id).or_default(), e);
    }
    advance(end, &mut mask, &mut since, &mut buckets);
    buckets.entry(mask).or_default().secs += end - since;

    let mut out: Vec<(u32, BucketAcc)> = buckets
        .into_iter()
        .filter(|(m, acc)| *m == 0 || acc.secs > 0.0 || acc.total.attempts > 0)
        .collect();
    out.sort_by(|a, b| (a.0 != 0).cmp(&(b.0 != 0)).then(b.1.secs.total_cmp(&a.1.secs)));
    out
}

fn record(c: &mut DefenseCounts, e: &Incoming) {
    c.attempts += 1;
    match e.defense {
        defense_type::MISS => c.miss += 1,
        defense_type::DODGE => c.dodge += 1,
        defense_type::PARRY => c.parry += 1,
        defense_type::DEFLECT => c.deflect += 1,
        defense_type::RESIST => c.resist += 1,
        defense_type::IMMUNE => c.immune += 1,
        defense_type::SHIELD => c.shielded += 1,
        _ => {}
    }
    c.damage += e.amount;
    c.absorbed += e.absorbed;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(t: f32, defense: i64) -> Incoming {
        Incoming {
            t,
            ability_id: 1,
            defense,
            amount: if defense == 0 { 100.0 } else { 0.0 },
            absorbed: 0.0,
        }
    }

    fn bucket(out: &[(u32, BucketAcc)], mask: u32) -> &BucketAcc {
        &out.iter().find(|(m, _)| *m == mask).unwrap().1
    }

    #[test]
    fn overlap_splits_into_exclusive_sets() {
        // A up 10–30, B up 20–40, fight 0–60
        let windows = vec![vec![(10.0, 30.0)], vec![(20.0, 40.0)]];
        let mut events = vec![
            hit(5.0, 0),
            hit(15.0, defense_type::DODGE),
            hit(25.0, 0),
            hit(35.0, 0),
            hit(50.0, 0),
        ];
        let out = bucketize(&windows, &mut events, 0.0, 60.0);

        assert_eq!(out[0].0, 0, "baseline first");
        let secs: f32 = out.iter().map(|(_, a)| a.secs).sum();
        assert_eq!(secs, 60.0, "buckets cover the fight once");
        assert_eq!(bucket(&out, 0).secs, 30.0);
        assert_eq!(bucket(&out, 0b01).secs, 10.0);
        assert_eq!(bucket(&out, 0b11).secs, 10.0);
        assert_eq!(bucket(&out, 0b10).secs, 10.0);
        assert_eq!(bucket(&out, 0).total.attempts, 2);
        assert_eq!(bucket(&out, 0b01).total.dodge, 1);
        assert_eq!(bucket(&out, 0b11).total.hits(), 1);
        assert_eq!(bucket(&out, 0b10).total.hits(), 1);
    }

    #[test]
    fn window_edges_are_half_open() {
        let windows = vec![vec![(10.0, 20.0)]];
        let mut events = vec![hit(10.0, 0), hit(20.0, 0)];
        let out = bucketize(&windows, &mut events, 0.0, 30.0);
        assert_eq!(bucket(&out, 1).total.attempts, 1, "hit as it goes up is covered");
        assert_eq!(bucket(&out, 0).total.attempts, 1, "hit as it drops is not");
    }

    #[test]
    fn defensive_pressed_after_exit_adds_nothing() {
        // Run-back press: the apply's combat time is capped at the end (60), so
        // its window is empty after clipping and no bucket for it exists
        let mut w = vec![(60.0, 60.0)];
        let windows = vec![merge(&mut w, 0.0, 60.0)];
        let mut events = vec![hit(30.0, 0)];
        let out = bucketize(&windows, &mut events, 0.0, 60.0);
        assert_eq!(out.len(), 1);
        assert_eq!(bucket(&out, 0).secs, 60.0);
        assert_eq!(bucket(&out, 0).total.attempts, 1);
    }

    #[test]
    fn time_range_clips_bucket_time() {
        let mut w = vec![(10.0, 30.0)];
        let windows = vec![merge(&mut w, 20.0, 40.0)];
        let mut events = vec![];
        let out = bucketize(&windows, &mut events, 20.0, 40.0);
        assert_eq!(bucket(&out, 0).secs, 10.0);
        assert_eq!(bucket(&out, 1).secs, 10.0);
    }
}
