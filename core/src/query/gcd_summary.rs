//! What each on-GCD press takes, and one GCD summary over a rotation.

use baras_types::{ChannelOutcome, GcdSlot, GcdSummary, is_long_gap};

use super::enemies::FROM_GROUP;
use super::press_times::PressTimes;
use super::*;
use crate::game_data::effect_id;
/// The rest of the raid dealing no damage this long is downtime (transition,
/// untargetable boss), not the player's delay
const RAID_QUIET_SECS: f32 = 7.0;

/// What the rest of the raid was doing, to tell downtime from a player's delay
#[derive(Debug, Default)]
pub(super) struct RaidActivity {
    /// Times other players and companions damaged an NPC, ascending; empty solo
    pub others_damage: Vec<f32>,
    /// Times the player died, ascending
    pub deaths: Vec<f32>,
}

impl RaidActivity {
    /// Downtime in `[from, to]`, the part of a gap past what the press at
    /// `press` takes: all of it if the player died in the gap, else the raid's
    /// quiet stretches inside it
    fn downtime(&self, press: f32, from: f32, to: f32) -> f32 {
        if self.deaths.iter().any(|d| (press..=to).contains(d)) {
            return to - from;
        }
        if self.others_damage.is_empty() {
            return 0.0;
        }
        let hits = &self.others_damage;
        let first = hits.partition_point(|t| *t < from);
        let last = hits.partition_point(|t| *t <= to);
        // No hit before or after the stretch: the raid's silence is only known inside it
        let before = first.checked_sub(1).map_or(from, |i| hits[i]);
        let after = hits.get(last).copied().unwrap_or(to);
        std::iter::once(before)
            .chain(hits[first..last].iter().copied())
            .chain(std::iter::once(after))
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|w| w[1] - w[0] >= RAID_QUIET_SECS)
            .map(|w| (w[1].min(to) - w[0].max(from)).max(0.0))
            .sum()
    }
}

impl EncounterQuery<'_> {
    /// Other players' damage times and `source_name`'s deaths, in combat
    /// (pre-combat rows have no combat time)
    pub(super) async fn query_raid_activity(
        &self,
        source_name: &str,
        time_range: Option<&TimeRange>,
    ) -> Result<RaidActivity, String> {
        let escaped = sql_escape(source_name);
        let time_filter = time_range
            .map(|tr| format!(" AND {}", tr.sql_filter()))
            .unwrap_or_default();
        let sql = format!(
            "SELECT DISTINCT combat_time_secs, effect_id = {death} AS is_death FROM events \
             WHERE combat_time_secs >= 0 \
               AND ((effect_id = {dmg} AND dmg_amount > 0 AND {FROM_GROUP} AND source_name <> '{escaped}') \
               OR (effect_id = {death} AND target_name = '{escaped}')){time_filter} \
             ORDER BY combat_time_secs ASC",
            death = effect_id::DEATH,
            dmg = effect_id::DAMAGE,
        );
        let mut activity = RaidActivity::default();
        for batch in &self.sql(&sql).await? {
            for (t, is_death) in col_f32(batch, 0)?.into_iter().zip(col_bool(batch, 1)?) {
                if is_death {
                    activity.deaths.push(t);
                } else {
                    activity.others_damage.push(t);
                }
            }
        }
        Ok(activity)
    }
}

/// One summary over the slots of every cycle, in-combat presses only; fills
/// each slot's `gap_downtime_secs`. `times`: measured over the same presses.
pub(super) fn gcd_summary(slots: &mut [GcdSlot], activity: &RaidActivity, times: &PressTimes) -> GcdSummary {
    let start = slots.partition_point(|s| s.gcd_ability.time_secs < 0.0);
    let slots = &mut slots[start..];

    let mut summary = GcdSummary {
        gcd_count: slots.len() as u32,
        expected_gcd_secs: times.gcd,
        ..Default::default()
    };
    let mut gaps = Vec::with_capacity(slots.len());
    for i in 1..slots.len() {
        let (prev, slot) = (&slots[i - 1], &slots[i]);
        let (press, next) = (prev.gcd_ability.time_secs, slot.gcd_ability.time_secs);
        let gap = next - press;
        let takes = times.takes(prev.gcd_ability.ability_id, prev.channel.as_ref());
        if is_long_gap(gap, takes) {
            let downtime = activity.downtime(press, press + takes, next);
            slots[i].gap_downtime_secs = downtime;
            summary.downtime_secs += downtime;
            if is_long_gap(gap - downtime, takes) {
                summary.long_gaps += 1;
                summary.lost_secs += gap - downtime - takes;
            }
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
    use baras_types::{ChannelPress, RotationEvent};

    /// Instant (not in the data)
    const INSTANT: i64 = 1;
    /// Ambush: 2.0s cast
    const CAST: i64 = 3394042071089152;
    /// Force Lightning: 3.0s channel
    const CHANNEL: i64 = 808252715565056;
    /// Solo: no other players, no deaths
    const NONE: RaidActivity = RaidActivity {
        others_damage: Vec::new(),
        deaths: Vec::new(),
    };

    /// Instants on a 1.4s GCD, then a 10s gap after 1.4 (8.6s past the GCD)
    fn gap_slots() -> [GcdSlot; 5] {
        [
            slot(0.0, INSTANT, None, None),
            slot(1.4, INSTANT, Some(1.4), None),
            slot(11.4, INSTANT, Some(10.0), None),
            slot(12.8, INSTANT, Some(1.4), None),
            slot(14.2, INSTANT, Some(1.4), None),
        ]
    }

    /// Instants appended on a 1.4s GCD after `slots`, so the GCD can be measured
    const TAIL: u32 = 9;

    fn summarize(slots: &[GcdSlot], activity: &RaidActivity) -> GcdSummary {
        summarize_slots(slots, activity).0
    }

    /// The summary and the slots with their gap downtime filled in
    fn summarize_slots(slots: &[GcdSlot], activity: &RaidActivity) -> (GcdSummary, Vec<GcdSlot>) {
        let end = slots.last().map_or(0.0, |s| s.gcd_ability.time_secs);
        let mut all: Vec<GcdSlot> = slots.to_vec();
        all.extend((1..=TAIL).map(|i| slot(end + i as f32 * 1.4, INSTANT, Some(1.4), None)));
        let presses: Vec<(f32, i64)> = all
            .iter()
            .filter(|s| s.gcd_ability.time_secs >= 0.0)
            .map(|s| (s.gcd_ability.time_secs, s.gcd_ability.ability_id))
            .collect();
        let summary = gcd_summary(&mut all, activity, &PressTimes::measure(&presses));
        (summary, all)
    }

    fn slot(time: f32, id: i64, gap: Option<f32>, channel: Option<ChannelOutcome>) -> GcdSlot {
        GcdSlot {
            gcd_ability: RotationEvent {
                time_secs: time,
                ability_id: id,
                ability_name: String::new(),
            },
            off_gcd: Vec::new(),
            gcd_gap: gap,
            gap_downtime_secs: 0.0,
            channel: channel.map(|outcome| ChannelPress {
                ticks: 4,
                full_ticks: 4,
                outcome,
                expected_secs: 3.0,
            }),
        }
    }

    #[test]
    fn long_gap_counts_and_loses_time() {
        let slots = [
            slot(0.0, INSTANT, None, None),
            slot(1.4, INSTANT, Some(1.4), None),
            slot(2.8, INSTANT, Some(1.4), None),
            slot(4.8, INSTANT, Some(2.0), None),
        ];
        let s = summarize(&slots, &NONE);
        assert_eq!((s.gcd_count, s.long_gaps), (4 + TAIL, 1));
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
        assert_eq!(summarize(&slots, &NONE).long_gaps, 0);
    }

    #[test]
    fn precasts_excluded() {
        let slots = [
            slot(-1.0, CHANNEL, None, Some(ChannelOutcome::Clipped)),
            slot(0.5, INSTANT, Some(1.5), None),
            slot(1.9, INSTANT, Some(1.4), None),
        ];
        let s = summarize(&slots, &NONE);
        assert_eq!((s.gcd_count, s.channels_clipped, s.long_gaps), (2 + TAIL, 0, 0));
    }

    #[test]
    fn channel_counts() {
        let slots = [
            slot(0.0, CHANNEL, None, Some(ChannelOutcome::Full)),
            slot(3.0, CHANNEL, Some(3.0), Some(ChannelOutcome::Clipped)),
            slot(6.0, CHANNEL, Some(3.0), Some(ChannelOutcome::Interrupted)),
        ];
        let s = summarize(&slots, &NONE);
        assert_eq!((s.channels_full, s.channels_clipped, s.channels_interrupted), (1, 1, 1));
    }

    #[test]
    fn raid_kept_hitting_gap_is_lost() {
        let activity = RaidActivity {
            others_damage: (0..24).map(|i| i as f32 * 0.5).collect(),
            deaths: Vec::new(),
        };
        let s = summarize(&gap_slots(), &activity);
        assert_eq!(s.long_gaps, 1);
        assert!((s.lost_secs - 8.6).abs() < 1e-3);
        assert_eq!(s.downtime_secs, 0.0);
    }

    #[test]
    fn raid_quiet_stretch_is_downtime() {
        // Raid hits until 3.0, silent until 11.0, hits again
        let mut hits: Vec<f32> = (0..=6).map(|i| i as f32 * 0.5).collect();
        hits.extend((22..24).map(|i| i as f32 * 0.5));
        let activity = RaidActivity {
            others_damage: hits,
            deaths: Vec::new(),
        };
        let s = summarize(&gap_slots(), &activity);
        assert!((s.downtime_secs - 8.0).abs() < 1e-3, "{}", s.downtime_secs);
        assert!((s.lost_secs - 0.6).abs() < 1e-3, "{}", s.lost_secs);
    }

    #[test]
    fn quiet_before_the_raids_first_hit_is_not_downtime() {
        // Raid first hits at 2.0 inside an 8.6s window and keeps hitting
        let activity = RaidActivity {
            others_damage: (4..40).map(|i| i as f32 * 0.5).collect(),
            deaths: Vec::new(),
        };
        assert_eq!(activity.downtime(0.0, 0.0, 8.6), 0.0);
    }

    #[test]
    fn short_raid_lull_is_lost() {
        // Raid silent 5.0 to 10.0: too short for downtime
        let mut hits: Vec<f32> = (0..=10).map(|i| i as f32 * 0.5).collect();
        hits.extend((20..24).map(|i| i as f32 * 0.5));
        let activity = RaidActivity {
            others_damage: hits,
            deaths: Vec::new(),
        };
        let s = summarize(&gap_slots(), &activity);
        assert_eq!(s.downtime_secs, 0.0);
        assert!((s.lost_secs - 8.6).abs() < 1e-3, "{}", s.lost_secs);
    }

    #[test]
    fn downtime_lands_on_the_slot_after_the_gap() {
        let activity = RaidActivity {
            others_damage: Vec::new(),
            deaths: vec![3.0],
        };
        let (_, slots) = summarize_slots(&gap_slots(), &activity);
        assert!((slots[2].gap_downtime_secs - 8.6).abs() < 1e-3);
        assert_eq!(slots[1].gap_downtime_secs, 0.0);
    }

    #[test]
    fn death_in_gap_is_downtime() {
        let activity = RaidActivity {
            others_damage: (0..24).map(|i| i as f32 * 0.5).collect(),
            deaths: vec![3.0],
        };
        let s = summarize(&gap_slots(), &activity);
        assert_eq!((s.long_gaps, s.lost_secs), (0, 0.0));
        assert!((s.downtime_secs - 8.6).abs() < 1e-3);
    }

    #[test]
    fn solo_gap_is_lost() {
        let s = summarize(&gap_slots(), &NONE);
        assert!((s.lost_secs - 8.6).abs() < 1e-3);
        assert_eq!(s.downtime_secs, 0.0);
    }
}
