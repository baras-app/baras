//! Channel presses classified full, clipped or interrupted by time: when the
//! press ended (its own Cancel/Interrupt, else the next on-GCD press) against
//! how long the channel runs for this player. Damage lines only measure the
//! tick interval, from consecutive ticks on one target, so targets walking
//! out, dying or being missed never read as a clip.

use std::collections::HashMap;

use baras_types::{ChannelOutcome, ChannelPress};

use super::press_times::BASE_GCD_SECS;
use super::*;
use crate::game_data::{channel_proc, channel_proc_effects, channel_secs, channel_ticks, effect_id, effect_type_id};

/// Hits on one target this close together are one tick (both weapons); a
/// press ending this close to its full length is full (pressed on the last tick)
pub(super) const TICK_MERGE_SECS: f32 = 0.15;
/// Ticks are looked for up to this multiple of the channel's base length
const WINDOW_CAP: f32 = 1.5;
/// A proc removed this close to the press was consumed by it
const PROC_MATCH_SECS: f32 = 0.1;

/// A player's channel lines: ticks, end events and consumed procs
#[derive(Debug, Default)]
pub(super) struct ChannelEvents {
    /// Ability id → (time, target id) of its damage/heal lines, ascending
    pub ticks: HashMap<i64, Vec<(f32, i64)>>,
    /// Ability id → (AbilityCancel/AbilityInterrupt time, is interrupt), ascending
    pub ends: HashMap<i64, Vec<(f32, bool)>>,
    /// Proc effect id → times it was removed from the player, ascending
    pub procs: HashMap<i64, Vec<f32>>,
}

impl EncounterQuery<'_> {
    /// Channel lines of `ids` cast by `source_name`, and the removals of
    /// channel procs from them, from the `log` table (pre-combat rows have
    /// negative times) narrowed by `time_condition`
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
        let join = |ids: &mut dyn Iterator<Item = i64>| ids.map(|id| id.to_string()).collect::<Vec<_>>().join(", ");
        let sql = format!(
            "{LOG_CTE} SELECT combat_time_secs, ability_id, effect_id, effect_type_id, target_id FROM log \
             WHERE source_name = '{source}' AND {time_condition} AND ( \
               (ability_id IN ({ids}) AND ( \
                 (effect_type_id = {apply} AND effect_id IN ({dmg}, {heal})) \
                 OR (effect_type_id = {event} AND effect_id IN ({cancel}, {interrupt})))) \
               OR (effect_type_id = {remove} AND effect_id IN ({procs}) AND target_name = '{source}')) \
             ORDER BY combat_time_secs ASC, line_number ASC",
            source = sql_escape(source_name),
            ids = join(&mut ids.iter().copied()),
            procs = join(&mut channel_proc_effects().chain([0])),
            apply = effect_type_id::APPLYEFFECT,
            dmg = effect_id::DAMAGE,
            heal = effect_id::HEAL,
            event = effect_type_id::EVENT,
            cancel = effect_id::ABILITYCANCEL,
            interrupt = effect_id::ABILITYINTERRUPT,
            remove = effect_type_id::REMOVEEFFECT,
        );
        for batch in &self.sql(&sql).await? {
            let (times, abilities) = (col_f32(batch, 0)?, col_i64(batch, 1)?);
            let (effects, types, targets) = (col_i64(batch, 2)?, col_i64(batch, 3)?, col_i64(batch, 4)?);
            for i in 0..times.len() {
                let (t, ability, effect) = (times[i], abilities[i], effects[i]);
                match (types[i], effect) {
                    (effect_type_id::REMOVEEFFECT, _) => events.procs.entry(effect).or_default().push(t),
                    (_, effect_id::ABILITYCANCEL) => events.ends.entry(ability).or_default().push((t, false)),
                    (_, effect_id::ABILITYINTERRUPT) => events.ends.entry(ability).or_default().push((t, true)),
                    _ => events.ticks.entry(ability).or_default().push((t, targets[i])),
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

/// How one press ended: the time and whether an interrupt ended it; None
/// when nothing ended it before its cap (it ran in full)
fn press_end(time: f32, id: i64, next: Option<f32>, events: &ChannelEvents) -> Option<(f32, bool)> {
    let cap = time + channel_secs(id)? * WINDOW_CAP;
    let own = events
        .ends
        .get(&id)
        .and_then(|ends| ends.iter().find(|(t, _)| *t > time && *t < cap))
        .copied();
    let next = next.filter(|t| *t < cap).map(|t| (t, false));
    match (own, next) {
        (Some(o), Some(n)) => Some(if o.0 <= n.0 { o } else { n }),
        (o, n) => o.or(n),
    }
}

/// Spacings between consecutive ticks on each target in `[from, until)`
fn target_spacings(ticks: &[(f32, i64)], from: f32, until: f32, out: &mut Vec<f32>) {
    let mut last: HashMap<i64, f32> = HashMap::new();
    for &(t, target) in &ticks[ticks.partition_point(|x| x.0 < from)..] {
        if t >= until {
            break;
        }
        match last.get(&target) {
            Some(prev) if t - prev <= TICK_MERGE_SECS => continue,
            Some(prev) => out.push(t - prev),
            None => {}
        }
        last.insert(target, t);
    }
}

/// `presses`: on-GCD (time, ability id), chronological; `gcd`: the player's
/// measured GCD, scaling the data interval when no ticks could be measured.
/// Output aligned with `presses`; None for abilities without a tick count.
pub(super) fn classify_channels(presses: &[(f32, i64)], events: &ChannelEvents, gcd: f32) -> Vec<Option<ChannelPress>> {
    let ends: Vec<Option<(f32, bool)>> = presses
        .iter()
        .enumerate()
        .map(|(i, &(time, id))| press_end(time, id, presses.get(i + 1).map(|n| n.0), events))
        .collect();

    // Per ability: median spacing of same-target ticks over its presses
    let mut spacings: HashMap<i64, Vec<f32>> = HashMap::new();
    for (i, &(time, id)) in presses.iter().enumerate() {
        if let (Some(secs), Some(_), Some(ticks)) = (channel_secs(id), channel_ticks(id), events.ticks.get(&id)) {
            let until = ends[i].map_or(time + secs * WINDOW_CAP, |e| e.0) + TICK_MERGE_SECS;
            target_spacings(ticks, time, until, spacings.entry(id).or_default());
        }
    }
    let medians: HashMap<i64, f32> = spacings
        .into_iter()
        .filter_map(|(id, s)| Some((id, median(s)?)))
        .collect();
    let interval = |id: i64| {
        medians.get(&id).copied().or_else(|| {
            let (secs, ticks) = (channel_secs(id)?, channel_ticks(id)?);
            Some(secs / f32::from(ticks - 1) * gcd / BASE_GCD_SECS)
        })
    };

    presses
        .iter()
        .zip(ends)
        .map(|(&(time, id), end)| {
            let data_ticks = channel_ticks(id)?;
            let interval = interval(id)?;
            let full = channel_proc(id)
                .filter(|(proc_id, _)| {
                    events
                        .procs
                        .get(proc_id)
                        .is_some_and(|ts| ts.iter().any(|t| (t - time).abs() <= PROC_MATCH_SECS))
                })
                .map_or(data_ticks, |(_, ticks)| ticks);
            let expected = f32::from(full - 1) * interval;
            let elapsed = end.map_or(f32::INFINITY, |e| e.0 - time);
            let (ticks, outcome) = if elapsed + TICK_MERGE_SECS >= expected {
                (full, ChannelOutcome::Full)
            } else {
                let landed = 1 + ((elapsed + TICK_MERGE_SECS) / interval) as u8;
                let outcome = if end.is_some_and(|e| e.1) {
                    ChannelOutcome::Interrupted
                } else {
                    ChannelOutcome::Clipped
                };
                (landed.min(full - 1), outcome)
            };
            Some(ChannelPress {
                ticks,
                full_ticks: full,
                outcome,
                expected_secs: expected,
            })
        })
        .collect()
}

fn median(mut values: Vec<f32>) -> Option<f32> {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3.0s channel, 4 ticks
    const INNERVATE: i64 = 1104395005591552;
    /// 3.0s channel, 7 ticks; 4 with Flame Engine consumed
    const HEAVY_FLAMETHROWER: i64 = 4502852303060992;
    const FLAME_ENGINE: i64 = 3182025305489408;
    const OTHER: i64 = 1;
    const GCD: f32 = 1.4;

    fn on(target: i64, ticks: &[f32]) -> Vec<(f32, i64)> {
        ticks.iter().map(|t| (*t, target)).collect()
    }

    fn events(mut ticks: Vec<(f32, i64)>, ends: &[(f32, bool)]) -> ChannelEvents {
        ticks.sort_by(|a, b| a.0.total_cmp(&b.0));
        ChannelEvents {
            ticks: HashMap::from([(INNERVATE, ticks)]),
            ends: HashMap::from([(INNERVATE, ends.to_vec())]),
            procs: HashMap::new(),
        }
    }

    fn first(presses: &[(f32, i64)], ev: &ChannelEvents) -> ChannelPress {
        classify_channels(presses, ev, GCD)[0].expect("a channel")
    }

    #[test]
    fn full_channel() {
        let c = first(
            &[(0.0, INNERVATE), (2.6, OTHER)],
            &events(on(9, &[0.0, 0.85, 1.70, 2.55]), &[]),
        );
        assert_eq!((c.outcome, c.ticks, c.full_ticks), (ChannelOutcome::Full, 4, 4));
        assert!((c.expected_secs - 2.55).abs() < 0.01);
    }

    #[test]
    fn clipped_by_next_press() {
        let c = first(&[(0.0, INNERVATE), (1.2, OTHER)], &events(on(9, &[0.0, 0.85]), &[]));
        assert_eq!((c.outcome, c.ticks), (ChannelOutcome::Clipped, 2));
    }

    #[test]
    fn cancel_after_last_tick_is_full() {
        let ev = events(on(9, &[0.0, 0.85, 1.70, 2.55]), &[(2.55, false)]);
        assert_eq!(
            first(&[(0.0, INNERVATE), (2.56, OTHER)], &ev).outcome,
            ChannelOutcome::Full
        );
    }

    #[test]
    fn next_press_just_before_last_tick_is_full() {
        let ev = events(on(9, &[0.0, 0.85, 1.70, 2.58]), &[]);
        let c = first(&[(0.0, INNERVATE), (2.50, OTHER)], &ev);
        assert_eq!((c.outcome, c.ticks), (ChannelOutcome::Full, 4));
    }

    #[test]
    fn interrupted() {
        let c = first(
            &[(0.0, INNERVATE), (2.0, OTHER)],
            &events(on(9, &[0.0, 0.85]), &[(1.0, true)]),
        );
        assert_eq!((c.outcome, c.ticks), (ChannelOutcome::Interrupted, 2));
    }

    #[test]
    fn back_to_back_same_channel() {
        let ev = events(on(9, &[0.0, 0.85, 1.0, 1.85, 2.70, 3.55]), &[]);
        let out = classify_channels(&[(0.0, INNERVATE), (1.0, INNERVATE), (4.0, OTHER)], &ev, GCD);
        let (a, b) = (out[0].unwrap(), out[1].unwrap());
        assert_eq!((a.outcome, a.ticks), (ChannelOutcome::Clipped, 2));
        assert_eq!((b.outcome, b.ticks), (ChannelOutcome::Full, 4));
    }

    #[test]
    fn target_walking_out_is_not_a_clip() {
        // Only two ticks land, nothing ended the channel early
        let c = first(&[(0.0, INNERVATE), (2.6, OTHER)], &events(on(9, &[0.0, 0.85]), &[]));
        assert_eq!((c.outcome, c.ticks), (ChannelOutcome::Full, 4));
    }

    #[test]
    fn staggered_targets_keep_the_interval() {
        let mut ticks = on(9, &[0.0, 0.85, 1.70, 2.55]);
        ticks.extend(on(7, &[0.3, 1.15, 2.0]));
        let c = first(&[(0.0, INNERVATE), (2.6, OTHER)], &events(ticks, &[]));
        assert!((c.expected_secs - 2.55).abs() < 0.01);
        assert_eq!(c.outcome, ChannelOutcome::Full);
    }

    #[test]
    fn last_press_no_next() {
        let c = first(&[(0.0, INNERVATE)], &events(on(9, &[0.0, 0.85, 1.70, 2.55]), &[]));
        assert_eq!(c.outcome, ChannelOutcome::Full);
    }

    #[test]
    fn no_ticks_scales_data_interval_by_gcd() {
        // 1.0s data interval at a 1.4s GCD: 0.933s, 2.8s channel
        let c = first(&[(0.0, INNERVATE), (2.0, OTHER)], &events(Vec::new(), &[]));
        assert!((c.expected_secs - 2.8).abs() < 0.01);
        assert_eq!((c.outcome, c.ticks), (ChannelOutcome::Clipped, 3));
    }

    #[test]
    fn consumed_proc_shortens_channel() {
        let ticks = on(9, &[0.3, 0.8, 1.3, 1.8]);
        let mut ev = ChannelEvents {
            ticks: HashMap::from([(HEAVY_FLAMETHROWER, ticks)]),
            ..Default::default()
        };
        let presses = [(0.0, HEAVY_FLAMETHROWER), (1.55, OTHER)];
        assert_eq!(first(&presses, &ev).outcome, ChannelOutcome::Clipped);
        ev.procs.insert(FLAME_ENGINE, vec![0.0]);
        let c = first(&presses, &ev);
        assert_eq!((c.outcome, c.ticks, c.full_ticks), (ChannelOutcome::Full, 4, 4));
    }

    #[test]
    fn mirror_class_proc_is_entered() {
        // Pulse Cannon with Pulse Engine
        assert_eq!(channel_proc(4547064696406016), Some((3172602147241984, 4)));
    }

    #[test]
    fn non_channel_has_no_result() {
        assert_eq!(
            classify_channels(&[(0.0, OTHER)], &ChannelEvents::default(), GCD),
            vec![None]
        );
    }
}
