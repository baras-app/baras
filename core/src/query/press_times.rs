//! What each on-GCD press takes for this player, measured from their own
//! presses: the GCD from gaps after instants, each cast from gaps after it.
//! Alacrity never enters: a player's GCD can sit on a 0.1s step while their
//! casts run faster, so each is read off the log on its own.

use std::collections::HashMap;

use baras_types::ChannelPress;

use crate::game_data::{cast_secs, channel_secs};

/// Base global cooldown, the scale for data times nothing was measured for
pub(super) const BASE_GCD_SECS: f32 = 1.5;
/// Gaps this close together are one spike (press jitter around one value)
const SPIKE_WIDTH_SECS: f32 = 0.03;
/// Fewer gaps than this show no spike to read
const MIN_SPIKE_GAPS: usize = 8;
/// A spike needs at least this many gaps, or a lone stray gap would be one
const MIN_SPIKE_HEIGHT: usize = 3;

/// The time a press really takes: gaps pile up there when the player
/// follows on at once, and one server tick later (1.4 and 1.5 both spike
/// on a 1.4s GCD), above it only for delays. The lowest spike at least
/// half as tall as the tallest, as the median of its gaps.
pub(super) fn spike_floor(gaps: &[f32]) -> Option<f32> {
    if gaps.len() < MIN_SPIKE_GAPS {
        return None;
    }
    let mut sorted = gaps.to_vec();
    sorted.sort_by(f32::total_cmp);
    // Gaps within the spike width from each gap up
    let spike = |i: usize| &sorted[i..sorted.partition_point(|g| *g <= sorted[i] + SPIKE_WIDTH_SECS)];
    let tallest = (0..sorted.len()).map(|i| spike(i).len()).max()?;
    if tallest < MIN_SPIKE_HEIGHT {
        return None;
    }
    let low = (0..sorted.len()).find(|&i| {
        let height = spike(i).len();
        height >= MIN_SPIKE_HEIGHT && height * 2 >= tallest
    })?;
    let gaps = spike(low);
    Some(gaps[gaps.len() / 2])
}

/// One player's measured GCD and cast times
#[derive(Debug)]
pub(super) struct PressTimes {
    pub gcd: f32,
    /// Cast ability → measured time from its press to the next
    casts: HashMap<i64, f32>,
}

impl PressTimes {
    /// `presses`: on-GCD (time, ability id), chronological
    pub(super) fn measure(presses: &[(f32, i64)]) -> Self {
        let mut after: HashMap<i64, Vec<f32>> = HashMap::new();
        let mut instants = Vec::new();
        for w in presses.windows(2) {
            let (id, gap) = (w[0].1, w[1].0 - w[0].0);
            if cast_secs(id).is_some() {
                after.entry(id).or_default().push(gap);
            } else if channel_secs(id).is_none() {
                instants.push(gap);
            }
        }
        Self {
            gcd: spike_floor(&instants).unwrap_or(BASE_GCD_SECS),
            casts: after
                .into_iter()
                .filter_map(|(id, gaps)| Some((id, spike_floor(&gaps)?)))
                .collect(),
        }
    }

    /// What a press takes before the next can follow: the GCD for instants,
    /// the full channel for a classified channel, a cast's measured time;
    /// data times scaled by the GCD where nothing was measured
    pub(super) fn takes(&self, ability_id: i64, channel: Option<&ChannelPress>) -> f32 {
        let own = match channel {
            Some(c) => c.expected_secs,
            None => self.casts.get(&ability_id).copied().unwrap_or_else(|| {
                cast_secs(ability_id)
                    .or_else(|| channel_secs(ability_id))
                    .map_or(0.0, |secs| secs * self.gcd / BASE_GCD_SECS)
            }),
        };
        own.max(self.gcd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Instant (not in the data)
    const INSTANT: i64 = 1;
    /// Ambush: 2.0s cast
    const CAST: i64 = 3394042071089152;

    /// `n` presses of `id`, each followed by an instant after `gap`, then
    /// that instant followed by another after 1.4s
    fn runs(id: i64, gap: f32, n: usize) -> Vec<(f32, i64)> {
        let mut out = Vec::new();
        for i in 0..n {
            let t = i as f32 * 10.0;
            out.extend([(t, id), (t + gap, INSTANT), (t + gap + 1.4, INSTANT)]);
        }
        out
    }

    #[test]
    fn floor_takes_lower_of_two_spikes() {
        // On-time presses at 1.40 and one tick late at 1.50, plus stray delays
        let gaps: Vec<f32> = [1.39, 1.40, 1.40, 1.41, 1.40, 1.40, 1.41, 1.39, 1.40, 1.40]
            .into_iter()
            .chain([1.50; 12])
            .chain([2.5, 3.1, 4.0])
            .collect();
        assert!((spike_floor(&gaps).unwrap() - 1.40).abs() < 0.005);
    }

    #[test]
    fn floor_ignores_a_lone_outlier() {
        // Spread-out gaps plus one 0.4s double activate: no real spike, no 0.4 GCD
        let gaps = [0.4, 1.41, 1.42, 1.6, 1.9, 2.2, 2.5, 2.8, 3.1];
        assert_ne!(spike_floor(&gaps), Some(0.4));
    }

    #[test]
    fn floor_needs_enough_presses() {
        assert_eq!(spike_floor(&[1.4, 1.4, 1.4]), None);
    }

    #[test]
    fn gcd_from_instant_gaps() {
        let times = PressTimes::measure(&runs(INSTANT, 1.4, 6));
        assert!((times.gcd - 1.4).abs() < 0.005);
    }

    #[test]
    fn gcd_defaults_without_instants() {
        assert_eq!(PressTimes::measure(&[(0.0, CAST), (2.0, CAST)]).gcd, BASE_GCD_SECS);
    }

    #[test]
    fn cast_measured_from_its_own_gaps() {
        // A high-alacrity player: Ambush takes 1.75s, not the 1.4-GCD scaled 1.87s
        let times = PressTimes::measure(&runs(CAST, 1.75, 10));
        assert!((times.takes(CAST, None) - 1.75).abs() < 0.005);
    }

    #[test]
    fn cast_falls_back_to_scaled_data() {
        let mut presses = runs(INSTANT, 1.4, 6);
        presses.extend([(100.0, CAST), (102.0, INSTANT)]);
        let times = PressTimes::measure(&presses);
        assert!((times.takes(CAST, None) - 2.0 * 1.4 / 1.5).abs() < 0.01);
    }

    #[test]
    fn instant_takes_the_gcd() {
        let times = PressTimes::measure(&runs(INSTANT, 1.4, 6));
        assert!((times.takes(INSTANT, None) - 1.4).abs() < 0.005);
    }
}
