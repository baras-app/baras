//! Compare pop-up, Timeline tab: each player's cooldown presses and the
//! bosses' casts over one window of a pull.

use super::off_gcd::player_off_gcd;
use super::*;
use crate::game_data::{effect_id, is_long_cooldown, is_off_gcd};

/// A boss ability whose casts are usually closer than this is left off the timeline
const SPAM_GAP_SECS: f32 = 10.0;

/// Whether the median gap between an ability's casts (in time order) is under
/// [`SPAM_GAP_SECS`]: its own cadence, so a short window decides as a long one does
fn spammed(times: &[f32]) -> bool {
    let mut gaps: Vec<f32> = times.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_by(f32::total_cmp);
    gaps.get(gaps.len() / 2).is_some_and(|&g| g < SPAM_GAP_SECS)
}
use baras_types::{CastMark, CastRow};

/// Append to the row named `name`, keeping rows in first-seen order
fn push(rows: &mut Vec<CastRow>, name: &str, mark: CastMark) {
    match rows.iter_mut().find(|r| r.name == name) {
        Some(row) => row.marks.push(mark),
        None => rows.push(CastRow {
            name: name.to_string(),
            marks: vec![mark],
        }),
    }
}

impl EncounterQuery<'_> {
    /// Every press of one player inside `window`, in order
    pub async fn query_player_casts(&self, name: &str, window: &TimeRange) -> Result<Vec<CastMark>, String> {
        let sql = format!(
            "SELECT combat_time_secs, ability_id, ability_name \
             FROM events WHERE effect_id = {} AND source_name = '{}' AND {} \
             ORDER BY combat_time_secs ASC, line_number ASC",
            effect_id::ABILITYACTIVATE,
            sql_escape(name),
            window.sql_filter()
        );
        let mut out = Vec::new();
        for batch in &self.sql(&sql).await? {
            let times = col_f32(batch, 0)?;
            let ids = col_i64(batch, 1)?;
            let abilities = col_strings(batch, 2)?;
            for i in 0..times.len() {
                out.push(CastMark {
                    time_secs: times[i],
                    ability_id: ids[i],
                    ability_name: abilities[i].clone(),
                    off_gcd: is_off_gcd(ids[i]),
                });
            }
        }
        // Abilities a gear piece takes off the GCD for this player
        let woven = player_off_gcd(&out.iter().map(|m| (m.time_secs, m.ability_id)).collect::<Vec<_>>());
        for m in &mut out {
            m.off_gcd |= woven.contains(&m.ability_id);
        }
        Ok(out)
    }

    /// `(cooldowns per player, casts per boss)` inside `window`. A cooldown is
    /// an off-GCD press or one with a 30s+ cooldown (adrenals included); a boss's
    /// abilities cast every few seconds are left out as noise.
    pub async fn query_compare_casts(&self, window: &TimeRange) -> Result<(Vec<CastRow>, Vec<CastRow>), String> {
        let sql = format!(
            "SELECT combat_time_secs, source_name, source_entity_type, source_class_id, \
                    ability_id, ability_name \
             FROM events WHERE effect_id = {} AND {} \
             ORDER BY combat_time_secs ASC, line_number ASC",
            effect_id::ABILITYACTIVATE,
            window.sql_filter()
        );
        let boss_classes = self.boss_class_ids().await?;
        let (mut players, mut bosses) = (Vec::new(), Vec::new());
        for batch in &self.sql(&sql).await? {
            let times = col_f32(batch, 0)?;
            let names = col_strings(batch, 1)?;
            let kinds = col_strings(batch, 2)?;
            let classes = col_i64(batch, 3)?;
            let ids = col_i64(batch, 4)?;
            let abilities = col_strings(batch, 5)?;
            for i in 0..times.len() {
                let rows = match kinds[i].as_str() {
                    "Player" if is_off_gcd(ids[i]) || is_long_cooldown(ids[i]) => &mut players,
                    "Npc" if boss_classes.contains(&classes[i]) => &mut bosses,
                    _ => continue,
                };
                push(
                    rows,
                    &names[i],
                    CastMark {
                        time_secs: times[i],
                        ability_id: ids[i],
                        ability_name: abilities[i].clone(),
                        off_gcd: false,
                    },
                );
            }
        }
        for row in &mut bosses {
            let mut times: hashbrown::HashMap<i64, Vec<f32>> = hashbrown::HashMap::new();
            for m in &row.marks {
                times.entry(m.ability_id).or_default().push(m.time_secs);
            }
            row.marks.retain(|m| !spammed(&times[&m.ability_id]));
        }
        bosses.retain(|r| !r.marks.is_empty());
        Ok((players, bosses))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spam_is_judged_by_the_gap_not_the_window() {
        // Every 5s: spam however short the window
        assert!(spammed(&[0.0, 5.0, 10.0]));
        // Twice, 15s apart: kept, as it would be in a longer window
        assert!(!spammed(&[0.0, 15.0]));
        assert!(!spammed(&[0.0, 15.0, 30.0]));
        // Once: nothing to judge
        assert!(!spammed(&[3.0]));
    }
}
