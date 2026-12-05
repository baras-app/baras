//! What each on-GCD press takes, and one GCD summary over a rotation.

use baras_types::{ChannelOutcome, ChannelPress, GcdSlot, GcdSummary, is_long_gap};

use crate::game_data::{cast_secs, channel_secs};

/// Base global cooldown, the scale for cast times
const BASE_GCD_SECS: f32 = 1.5;

/// Neither a cast nor a channel
fn is_instant(ability_id: i64) -> bool {
    cast_secs(ability_id).is_none() && channel_secs(ability_id).is_none()
}

/// Median gap after instant on-GCD presses (casts and channels run longer);
/// the base GCD when there are none. `presses`: (time, ability id), chronological.
pub(super) fn expected_gcd_secs(presses: &[(f32, i64)]) -> f32 {
    let mut gaps: Vec<f32> = presses
        .windows(2)
        .filter(|w| is_instant(w[0].1))
        .map(|w| w[1].0 - w[0].0)
        .collect();
    gaps.sort_by(f32::total_cmp);
    gaps.get(gaps.len() / 2).copied().unwrap_or(BASE_GCD_SECS)
}

/// What a press takes before the next one can follow: the expected GCD for
/// instants, the full channel at this press's tick rate for a classified
/// channel, and the cast (or unclassified channel) time scaled like the GCD
pub(super) fn press_takes_secs(ability_id: i64, channel: Option<&ChannelPress>, expected_gcd: f32) -> f32 {
    let own = match channel {
        Some(c) => c.expected_secs,
        None => cast_secs(ability_id)
            .or_else(|| channel_secs(ability_id))
            .map_or(0.0, |secs| secs * expected_gcd / BASE_GCD_SECS),
    };
    own.max(expected_gcd)
}

/// One summary over the slots of every cycle, in-combat presses only
pub(super) fn gcd_summary(slots: &[&GcdSlot]) -> GcdSummary {
    let slots: Vec<&GcdSlot> = slots
        .iter()
        .copied()
        .filter(|s| s.gcd_ability.time_secs >= 0.0)
        .collect();
    let presses: Vec<(f32, i64)> = slots
        .iter()
        .map(|s| (s.gcd_ability.time_secs, s.gcd_ability.ability_id))
        .collect();
    let expected_gcd = expected_gcd_secs(&presses);

    let mut summary = GcdSummary {
        gcd_count: slots.len() as u32,
        expected_gcd_secs: expected_gcd,
        ..Default::default()
    };
    let mut gaps = Vec::with_capacity(slots.len());
    for pair in slots.windows(2) {
        let gap = pair[1].gcd_ability.time_secs - pair[0].gcd_ability.time_secs;
        let takes = press_takes_secs(pair[0].gcd_ability.ability_id, pair[0].channel.as_ref(), expected_gcd);
        if is_long_gap(gap, takes) {
            summary.long_gaps += 1;
            summary.lost_secs += gap - takes;
        }
        gaps.push(gap);
    }
    gaps.sort_by(f32::total_cmp);
    summary.median_gap_secs = gaps.get(gaps.len() / 2).copied().unwrap_or(0.0);

    for channel in slots.iter().filter_map(|s| s.channel) {
        match channel.outcome {
            ChannelOutcome::Full => summary.channels_full += 1,
            ChannelOutcome::Clipped => summary.channels_clipped += 1,
            ChannelOutcome::Interrupted => summary.channels_interrupted += 1,
        }
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use baras_types::RotationEvent;

    /// Instant (not in the data)
    const INSTANT: i64 = 1;
    /// Ambush: 2.0s cast
    const CAST: i64 = 3394042071089152;
    /// Force Lightning: 3.0s channel
    const CHANNEL: i64 = 808252715565056;

    fn slot(time: f32, id: i64, gap: Option<f32>, channel: Option<ChannelOutcome>) -> GcdSlot {
        GcdSlot {
            gcd_ability: RotationEvent {
                time_secs: time,
                ability_id: id,
                ability_name: String::new(),
            },
            off_gcd: Vec::new(),
            gcd_gap: gap,
            channel: channel.map(|outcome| ChannelPress {
                ticks: 4,
                full_ticks: 4,
                outcome,
                expected_secs: 3.0,
            }),
        }
    }

    #[test]
    fn expected_gcd_ignores_casts_and_channels() {
        let presses = [
            (0.0, INSTANT),
            (1.4, INSTANT),
            (2.8, INSTANT),
            (4.3, CAST),
            (6.8, INSTANT),
            (8.2, INSTANT),
        ];
        assert!((expected_gcd_secs(&presses) - 1.4).abs() < 1e-4);
    }

    #[test]
    fn expected_gcd_defaults_without_instants() {
        assert_eq!(expected_gcd_secs(&[(0.0, CAST), (2.0, CAST)]), BASE_GCD_SECS);
    }

    #[test]
    fn cast_takes_scaled_cast_time() {
        let takes = press_takes_secs(CAST, None, 1.4);
        assert!((takes - 2.0 * 1.4 / 1.5).abs() < 1e-4);
    }

    #[test]
    fn long_gap_counts_and_loses_time() {
        let slots = [
            slot(0.0, INSTANT, None, None),
            slot(1.4, INSTANT, Some(1.4), None),
            slot(2.8, INSTANT, Some(1.4), None),
            slot(4.8, INSTANT, Some(2.0), None),
        ];
        let s = gcd_summary(&slots.iter().collect::<Vec<_>>());
        assert_eq!((s.gcd_count, s.long_gaps), (4, 1));
        assert!((s.lost_secs - 0.6).abs() < 1e-4);
    }

    #[test]
    fn cast_gap_not_long() {
        let slots = [
            slot(0.0, INSTANT, None, None),
            slot(1.4, INSTANT, Some(1.4), None),
            slot(2.8, CAST, Some(1.4), None),
            slot(4.75, INSTANT, Some(1.95), None),
        ];
        assert_eq!(gcd_summary(&slots.iter().collect::<Vec<_>>()).long_gaps, 0);
    }

    #[test]
    fn precasts_excluded() {
        let slots = [
            slot(-1.0, CHANNEL, None, Some(ChannelOutcome::Clipped)),
            slot(0.5, INSTANT, Some(1.5), None),
            slot(1.9, INSTANT, Some(1.4), None),
        ];
        let s = gcd_summary(&slots.iter().collect::<Vec<_>>());
        assert_eq!((s.gcd_count, s.channels_clipped, s.long_gaps), (2, 0, 0));
    }

    #[test]
    fn channel_counts() {
        let slots = [
            slot(0.0, CHANNEL, None, Some(ChannelOutcome::Full)),
            slot(3.0, CHANNEL, Some(3.0), Some(ChannelOutcome::Clipped)),
            slot(6.0, CHANNEL, Some(3.0), Some(ChannelOutcome::Interrupted)),
        ];
        let s = gcd_summary(&slots.iter().collect::<Vec<_>>());
        assert_eq!((s.channels_full, s.channels_clipped, s.channels_interrupted), (1, 1, 1));
    }
}
