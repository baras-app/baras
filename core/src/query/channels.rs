//! Channel presses classified full, clipped or interrupted from their ticks.
//! A full channel lands `channel_ticks` ticks (one at activation, one per
//! interval); talents and alacrity shorten the interval, never drop a tick.

use std::collections::HashMap;

use baras_types::{ChannelOutcome, ChannelPress};

use super::*;
use crate::game_data::{channel_secs, channel_ticks, effect_id, effect_type_id};

/// Hits this close together are one tick (several targets, both weapons),
/// and a press's last tick may be logged this long after its end
pub(super) const TICK_MERGE_SECS: f32 = 0.15;
/// A channel can't run past this multiple of its base length
const WINDOW_CAP: f32 = 1.5;

/// Damage/heal lines and end events of a player's channels
#[derive(Debug, Default)]
pub(super) struct ChannelEvents {
    /// Ability id → times of its damage/heal lines, ascending
    pub ticks: HashMap<i64, Vec<f32>>,
    /// Ability id → (AbilityCancel/AbilityInterrupt time, is interrupt), ascending
    pub ends: HashMap<i64, Vec<(f32, bool)>>,
}

impl EncounterQuery<'_> {
    /// Damage/heal lines and Cancel/Interrupt events of `ids` cast by
    /// `source_name`, from the `log` table (pre-combat rows have negative
    /// times) narrowed by `time_condition`
    pub(super) async fn query_channel_events(
        &self,
        source_name: &str,
        ids: &[i64],
        time_condition: &str,
    ) -> Result<ChannelEvents, String> {
        let mut events = ChannelEvents::default();
        if ids.is_empty() {
            return Ok(events);
        }
        let ids: Vec<String> = ids.iter().map(i64::to_string).collect();
        let sql = format!(
            "{LOG_CTE} SELECT combat_time_secs, ability_id, effect_id FROM log \
             WHERE ability_id IN ({}) AND source_name = '{}' AND {time_condition} AND ( \
               (effect_type_id = {} AND effect_id IN ({}, {})) \
               OR (effect_type_id = {} AND effect_id IN ({}, {}))) \
             ORDER BY combat_time_secs ASC, line_number ASC",
            ids.join(", "),
            sql_escape(source_name),
            effect_type_id::APPLYEFFECT,
            effect_id::DAMAGE,
            effect_id::HEAL,
            effect_type_id::EVENT,
            effect_id::ABILITYCANCEL,
            effect_id::ABILITYINTERRUPT,
        );
        for batch in &self.sql(&sql).await? {
            let (times, abilities, effects) = (col_f32(batch, 0)?, col_i64(batch, 1)?, col_i64(batch, 2)?);
            for ((t, ability), effect) in times.into_iter().zip(abilities).zip(effects) {
                match effect {
                    effect_id::ABILITYCANCEL => events.ends.entry(ability).or_default().push((t, false)),
                    effect_id::ABILITYINTERRUPT => events.ends.entry(ability).or_default().push((t, true)),
                    _ => events.ticks.entry(ability).or_default().push(t),
                }
            }
        }
        Ok(events)
    }
}

/// Ability ids among `presses` that are channels with a known tick count
pub(super) fn channel_ids(presses: &[(f32, i64)]) -> Vec<i64> {
    let mut ids: Vec<i64> = presses
        .iter()
        .map(|p| p.1)
        .filter(|id| channel_ticks(*id).is_some())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// One press measured: its tick instants and whether an interrupt ended it
struct Measured {
    ability_id: i64,
    instants: Vec<f32>,
    interrupted: bool,
}

/// `presses`: on-GCD (time, ability id), chronological. Output aligned with
/// `presses`; None for abilities without a channel tick count.
pub(super) fn classify_channels(presses: &[(f32, i64)], events: &ChannelEvents) -> Vec<Option<ChannelPress>> {
    let measured: Vec<Option<Measured>> = presses
        .iter()
        .enumerate()
        .map(|(i, &(time, id))| measure(time, id, presses.get(i + 1), events))
        .collect();

    // Per ability: full tick count (data, raised by what presses land) and
    // the median tick spacing over its presses
    let mut by_ability: HashMap<i64, Vec<&Measured>> = HashMap::new();
    for m in measured.iter().flatten() {
        by_ability.entry(m.ability_id).or_default().push(m);
    }
    let baselines: HashMap<i64, (u8, Option<f32>)> = by_ability
        .into_iter()
        .filter_map(|(id, uses)| {
            let data = channel_ticks(id)?;
            let landed: Vec<u8> = uses.iter().map(|m| m.instants.len() as u8).collect();
            let bar = (uses.len() / 10).max(1);
            let highest = landed.iter().copied().max().unwrap_or(0);
            let full = (data + 1..=highest)
                .rev()
                .find(|n| landed.iter().filter(|l| **l >= *n).count() >= bar)
                .unwrap_or(data);
            let spacings: Vec<f32> = uses.iter().filter_map(|m| median_spacing(&m.instants)).collect();
            Some((id, (full, median(spacings))))
        })
        .collect();

    measured
        .into_iter()
        .map(|m| {
            let m = m?;
            let (full, ability_spacing) = *baselines.get(&m.ability_id)?;
            let data_ticks = channel_ticks(m.ability_id)?;
            let interval = median_spacing(&m.instants)
                .or(ability_spacing)
                .unwrap_or_else(|| channel_secs(m.ability_id).unwrap_or(0.0) / f32::from(data_ticks - 1));
            let ticks = m.instants.len() as u8;
            let outcome = match (ticks >= full, m.interrupted) {
                (true, _) => ChannelOutcome::Full,
                (false, true) => ChannelOutcome::Interrupted,
                (false, false) => ChannelOutcome::Clipped,
            };
            Some(ChannelPress {
                ticks,
                full_ticks: full,
                outcome,
                expected_secs: f32::from(full - 1) * interval,
            })
        })
        .collect()
}

/// The ticks one press landed: from its activation to the first of the next
/// press, its own Cancel/Interrupt and the window cap
fn measure(time: f32, id: i64, next: Option<&(f32, i64)>, events: &ChannelEvents) -> Option<Measured> {
    channel_ticks(id)?;
    let cap = time + channel_secs(id)? * WINDOW_CAP;
    let end_event = events
        .ends
        .get(&id)
        .and_then(|ends| ends.iter().find(|(t, _)| *t > time && *t < cap))
        .copied();
    let next_time = next.map_or(f32::INFINITY, |n| n.0);
    let end = end_event.map_or(cap, |e| e.0).min(next_time).min(cap);
    let interrupted = end_event.is_some_and(|(t, interrupt)| interrupt && t <= end);
    // The next press of the same channel owns the ticks from its activation on
    let limit = if next.is_some_and(|n| n.1 == id) {
        (end + TICK_MERGE_SECS).min(next_time)
    } else {
        end + TICK_MERGE_SECS
    };

    let ticks = events.ticks.get(&id).map(Vec::as_slice).unwrap_or_default();
    let mut instants: Vec<f32> = Vec::new();
    for &t in &ticks[ticks.partition_point(|t| *t < time)..] {
        if t >= limit {
            break;
        }
        if instants.last().is_none_or(|last| t - last > TICK_MERGE_SECS) {
            instants.push(t);
        }
    }
    Some(Measured {
        ability_id: id,
        instants,
        interrupted,
    })
}

/// Median time between consecutive tick instants; None below two ticks
fn median_spacing(instants: &[f32]) -> Option<f32> {
    median(instants.windows(2).map(|w| w[1] - w[0]).collect())
}

fn median(mut values: Vec<f32>) -> Option<f32> {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use baras_types::ChannelOutcome;

    /// 3.0s channel, 4 ticks
    const INNERVATE: i64 = 1104395005591552;
    const OTHER: i64 = 1;

    fn events(ticks: &[f32], ends: &[(f32, bool)]) -> ChannelEvents {
        ChannelEvents {
            ticks: HashMap::from([(INNERVATE, ticks.to_vec())]),
            ends: HashMap::from([(INNERVATE, ends.to_vec())]),
        }
    }

    fn first(presses: &[(f32, i64)], ev: &ChannelEvents) -> ChannelPress {
        classify_channels(presses, ev)[0].expect("Innervate is a channel")
    }

    #[test]
    fn full_channel() {
        let c = first(
            &[(0.0, INNERVATE), (2.6, OTHER)],
            &events(&[0.0, 0.85, 1.70, 2.55], &[]),
        );
        assert_eq!((c.outcome, c.ticks, c.full_ticks), (ChannelOutcome::Full, 4, 4));
        assert!((c.expected_secs - 2.55).abs() < 0.01);
    }

    #[test]
    fn clipped_by_next_press() {
        let c = first(&[(0.0, INNERVATE), (1.2, OTHER)], &events(&[0.0, 0.85], &[]));
        assert_eq!((c.outcome, c.ticks), (ChannelOutcome::Clipped, 2));
    }

    #[test]
    fn cancel_after_last_tick_is_full() {
        let ev = events(&[0.0, 0.85, 1.70, 2.55], &[(2.55, false)]);
        let c = first(&[(0.0, INNERVATE), (2.56, OTHER)], &ev);
        assert_eq!(c.outcome, ChannelOutcome::Full);
    }

    #[test]
    fn last_tick_just_after_next_press() {
        let c = first(
            &[(0.0, INNERVATE), (2.50, OTHER)],
            &events(&[0.0, 0.85, 1.70, 2.58], &[]),
        );
        assert_eq!((c.outcome, c.ticks), (ChannelOutcome::Full, 4));
    }

    #[test]
    fn interrupted() {
        let c = first(&[(0.0, INNERVATE), (2.0, OTHER)], &events(&[0.0, 0.85], &[(1.0, true)]));
        assert_eq!((c.outcome, c.ticks), (ChannelOutcome::Interrupted, 2));
    }

    #[test]
    fn back_to_back_same_channel() {
        let ev = events(&[0.0, 0.85, 1.0, 1.85, 2.70, 3.55], &[]);
        let out = classify_channels(&[(0.0, INNERVATE), (1.0, INNERVATE), (4.0, OTHER)], &ev);
        let (a, b) = (out[0].unwrap(), out[1].unwrap());
        assert_eq!((a.outcome, a.ticks), (ChannelOutcome::Clipped, 2));
        assert_eq!((b.outcome, b.ticks), (ChannelOutcome::Full, 4));
    }

    #[test]
    fn cancel_then_same_channel_keeps_its_tick() {
        // Moved at 0.9 (Cancel), re-channelled at 1.0: the 1.0 tick is the second press's
        let ev = events(&[0.0, 0.8, 1.0, 1.85, 2.70, 3.55], &[(0.9, false)]);
        let out = classify_channels(&[(0.0, INNERVATE), (1.0, INNERVATE), (5.0, OTHER)], &ev);
        assert_eq!((out[0].unwrap().ticks, out[1].unwrap().ticks), (2, 4));
    }

    #[test]
    fn aoe_ticks_merge() {
        let ev = events(&[0.0, 0.01, 0.85, 0.86, 0.87, 1.70, 2.55, 2.56], &[]);
        let c = first(&[(0.0, INNERVATE), (2.6, OTHER)], &ev);
        assert_eq!(c.ticks, 4);
    }

    #[test]
    fn last_press_no_next() {
        let c = first(&[(0.0, INNERVATE)], &events(&[0.0, 0.85, 1.70, 2.55], &[]));
        assert_eq!(c.outcome, ChannelOutcome::Full);
    }

    #[test]
    fn raised_by_observed() {
        // 10 presses 10s apart; two of them land 5 ticks
        let presses: Vec<(f32, i64)> = (0..10).map(|i| (i as f32 * 10.0, INNERVATE)).collect();
        let ticks: Vec<f32> = (0..10)
            .flat_map(|i| {
                let n = if i < 2 { 5 } else { 4 };
                (0..n).map(move |k| i as f32 * 10.0 + k as f32 * 0.6)
            })
            .collect();
        let out = classify_channels(&presses, &events(&ticks, &[]));
        assert!(out.iter().all(|c| c.unwrap().full_ticks == 5));
    }

    #[test]
    fn non_channel_has_no_result() {
        assert_eq!(
            classify_channels(&[(0.0, OTHER)], &ChannelEvents::default()),
            vec![None]
        );
    }
}
