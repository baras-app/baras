//! Crit shares and GCD press intervals for one player (training dummy view).

use std::collections::HashMap;

use baras_types::{AbilityInterval, GcdAnalysis, GcdPress};

use super::channels::{ChannelEvents, channel_ids, classify_channels};
use super::off_gcd::player_off_gcd;
use super::press_times::PressTimes;
use super::*;
use crate::game_data::{effect_id, is_off_gcd};

/// Events logged before combat started carry no combat time (or a negative
/// one); buffs and pre-casts there are not part of the parse
const IN_COMBAT: &str = "combat_time_secs >= 0";

impl EncounterQuery<'_> {
    /// `(crit rate, crit damage share)` of a player's damage, each 0-100.
    pub async fn query_crit_shares(&self, source_name: &str) -> Result<(f32, f32), String> {
        let sql = format!(
            "SELECT COUNT(*), SUM(CASE WHEN is_crit THEN 1 ELSE 0 END), \
                    SUM(dmg_amount), SUM(CASE WHEN is_crit THEN dmg_amount ELSE 0 END) \
             FROM events WHERE dmg_amount > 0 AND source_id != target_id AND source_name = '{}' \
               AND {IN_COMBAT}",
            sql_escape(source_name)
        );
        let pct = |part: f64, whole: f64| {
            if whole > 0.0 {
                (part / whole * 100.0) as f32
            } else {
                0.0
            }
        };
        for batch in &self.sql(&sql).await? {
            let (hits, crits) = (col_f64(batch, 0)?, col_f64(batch, 1)?);
            let (dmg, crit_dmg) = (col_f64(batch, 2)?, col_f64(batch, 3)?);
            if let Some(i) = (0..hits.len()).next() {
                return Ok((pct(crits[i], hits[i]), pct(crit_dmg[i], dmg[i])));
            }
        }
        Ok((0.0, 0.0))
    }

    /// A player's on-GCD presses and the time between them.
    pub async fn query_gcd_analysis(&self, source_name: &str) -> Result<GcdAnalysis, String> {
        let sql = format!(
            "SELECT combat_time_secs, ability_id, ability_name \
             FROM events WHERE effect_id = {} AND source_name = '{}' AND {IN_COMBAT} \
             ORDER BY combat_time_secs ASC, line_number ASC",
            effect_id::ABILITYACTIVATE,
            sql_escape(source_name)
        );
        let mut presses: Vec<(f32, i64, String)> = Vec::new();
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
        let woven = player_off_gcd(&presses.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>());
        presses.retain(|(_, id, _)| !is_off_gcd(*id) && !woven.contains(id));
        let pairs: Vec<(f32, i64)> = presses.iter().map(|p| (p.0, p.1)).collect();
        let events = self
            .query_channel_events(source_name, &channel_ids(&pairs), IN_COMBAT)
            .await?;
        Ok(analyze(&presses, &events))
    }
}

/// Value at quantile `q` (0-1) of an ascending slice
fn quantile(sorted: &[f32], q: f32) -> f32 {
    sorted[((sorted.len() - 1) as f32 * q) as usize]
}

fn analyze(presses: &[(f32, i64, String)], events: &ChannelEvents) -> GcdAnalysis {
    let mut all: Vec<f32> = presses.windows(2).map(|p| p[1].0 - p[0].0).collect();
    all.sort_by(f32::total_cmp);
    let pairs: Vec<(f32, i64)> = presses.iter().map(|p| (p.0, p.1)).collect();
    let times = PressTimes::measure(&pairs);
    let typical = times.gcd;
    let channels = classify_channels(&pairs, events, typical);

    let mut timeline = Vec::with_capacity(presses.len().saturating_sub(1));
    // Per ability: its name, the intervals that followed it and what it took
    let mut following: HashMap<i64, (&str, Vec<f32>, Vec<f32>)> = HashMap::new();
    for (pair, channel) in presses.windows(2).zip(&channels) {
        let ((time, id, name), (next_time, next_id, next)) = (&pair[0], &pair[1]);
        let interval = next_time - time;
        let takes = times.takes(*id, channel.as_ref());
        let entry = following.entry(*id).or_insert((name, Vec::new(), Vec::new()));
        entry.1.push(interval);
        entry.2.push(takes);
        timeline.push(GcdPress {
            time_secs: *time,
            interval_secs: interval,
            ability: name.clone(),
            ability_id: *id,
            next: next.clone(),
            next_id: *next_id,
            expected_secs: takes,
            channel: *channel,
        });
    }

    let mut abilities: Vec<AbilityInterval> = following
        .into_iter()
        .map(|(id, (name, mut gaps, mut takes))| {
            gaps.sort_by(f32::total_cmp);
            takes.sort_by(f32::total_cmp);
            AbilityInterval {
                ability_id: id,
                ability_name: name.to_string(),
                uses: gaps.len() as u32,
                median_secs: quantile(&gaps, 0.5),
                longest_secs: gaps[gaps.len() - 1],
                expected_secs: quantile(&takes, 0.5),
            }
        })
        .collect();
    abilities.sort_by(|a, b| b.uses.cmp(&a.uses).then(a.ability_name.cmp(&b.ability_name)));
    GcdAnalysis {
        gcd_count: presses.len() as u32,
        typical_gcd_secs: typical,
        intervals_secs: all,
        presses: timeline,
        abilities,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use baras_types::ChannelOutcome;

    /// 3.0s channel, 4 ticks
    const INNERVATE: i64 = 1104395005591552;
    const INSTANT: i64 = 1;

    #[test]
    fn always_clipped_channel_reads_clipped() {
        // Every Innervate is cut after 2 ticks: the parse alone would call 2 full
        let mut presses = Vec::new();
        let mut events = ChannelEvents::default();
        for i in 0..4 {
            let t = i as f32 * 5.0;
            presses.extend([
                (t, INNERVATE, "Innervate".to_string()),
                (t + 1.2, INSTANT, "x".to_string()),
            ]);
            events
                .ticks
                .entry(INNERVATE)
                .or_default()
                .extend([(t, 9), (t + 0.85, 9)]);
        }
        let gcd = analyze(&presses, &events);
        let channel = gcd.presses[0].channel.expect("Innervate is a channel");
        assert_eq!((channel.outcome, channel.full_ticks), (ChannelOutcome::Clipped, 4));
    }
}
