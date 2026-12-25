//! Deaths no hit, fall line or NPC on the death line explains: a fall from
//! the player's height, a /stuck, or unknown.

use super::death_recap::FALL_NAME;
use super::*;
use crate::query::QueryError;

/// A drop this high (meters) within [`FALL_LOOKBACK_SECS`] before a death
/// nothing else explains is a fall the game logged no damage for (void, kill volume)
const FALL_DROP_M: f32 = 5.0;
const FALL_LOOKBACK_SECS: f32 = 4.0;
/// An unexplained death this close to the pull's end is likely a /stuck:
/// players stuck out of a wipe in its last seconds
const STUCK_TAIL_SECS: f32 = 15.0;
/// Half the raid dying within this window is a mechanic wipe, never a /stuck:
/// players don't all stuck in the same two seconds
const BURST_SECS: f32 = 2.0;

#[derive(Debug, Clone, Copy, Default)]
pub struct RecapFight {
    pub end: Option<f32>,
    pub raid_size: u8,
    pub unexplained_deaths_are_stuck: bool,
}

impl FightQuery<'_> {
    pub(super) async fn death_times(&self) -> Result<Vec<f32>, QueryError> {
        let mut times: Vec<f32> = self
            .query_player_deaths(false)
            .await?
            .into_iter()
            .map(|d| d.death_time_secs)
            .collect();
        times.sort_by(f32::total_cmp);
        Ok(times)
    }

    /// A fall when the player dropped [`FALL_DROP_M`] just before; else a /stuck on a fight that says so or in
    /// the pull's last [`STUCK_TAIL_SECS`], unless half the raid died with it.
    pub(super) async fn unexplained(
        &self,
        name: &str,
        death_time: f32,
        fight: RecapFight,
        all_deaths: &[f32],
    ) -> Result<(Option<DeathRecapKillingBlow>, Option<StuckVerdict>), QueryError> {
        if self.dropped_before(name, death_time).await? {
            let fell = DeathRecapKillingBlow {
                ability_name: FALL_NAME.to_string(),
                source_name: String::new(),
                amount: 0,
                overkill: 0,
                is_crit: false,
                damage_type: String::new(),
                no_damage: true,
            };
            return Ok((Some(fell), None));
        }
        if in_burst(death_time, all_deaths, fight.raid_size) {
            return Ok((None, None));
        }
        let stuck = if fight.unexplained_deaths_are_stuck {
            Some(StuckVerdict::ByElimination)
        } else {
            fight
                .end
                .filter(|end| end - death_time <= STUCK_TAIL_SECS)
                .map(|_| StuckVerdict::Likely)
        };
        Ok((None, stuck))
    }

    async fn dropped_before(&self, name: &str, death_time: f32) -> Result<bool, QueryError> {
        let name = sql_escape(name);
        let sql = format!(
            r#"
            SELECT CASE WHEN source_name = '{name}' THEN source_z ELSE target_z END
            FROM events
            WHERE (source_name = '{name}' OR target_name = '{name}')
              AND combat_time_secs >= {}
              AND combat_time_secs <= {death_time}
            ORDER BY combat_time_secs ASC, line_number ASC
            "#,
            death_time - FALL_LOOKBACK_SECS,
        );
        let mut heights = Vec::new();
        for batch in &self.sql(&sql).await? {
            heights.extend(col_opt_f32(batch, 0)?.into_iter().flatten());
        }
        let top = heights.iter().copied().fold(f32::MIN, f32::max);
        Ok(heights.last().is_some_and(|&at_death| top - at_death >= FALL_DROP_M))
    }
}

fn in_burst(t: f32, deaths: &[f32], raid_size: u8) -> bool {
    let need = (raid_size as usize / 2).max(2);
    deaths
        .iter()
        .filter(|&&start| start <= t && t - start <= BURST_SECS)
        .any(|&start| {
            deaths
                .iter()
                .filter(|&&d| d >= start && d - start <= BURST_SECS)
                .count()
                >= need
        })
}
