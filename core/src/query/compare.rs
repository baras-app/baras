//! Compare pop-up, Timeline tab: each player's cooldown presses and the
//! bosses' casts over one window of a pull.

use super::off_gcd::player_off_gcd;
use super::*;
use crate::game_data::{effect_id, is_boss, is_defensive_ability, is_off_gcd};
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
    /// an off-GCD or defensive press: the rotation itself is left out.
    pub async fn query_compare_casts(&self, window: &TimeRange) -> Result<(Vec<CastRow>, Vec<CastRow>), String> {
        let sql = format!(
            "SELECT combat_time_secs, source_name, source_entity_type, source_class_id, \
                    ability_id, ability_name \
             FROM events WHERE effect_id = {} AND {} \
             ORDER BY combat_time_secs ASC, line_number ASC",
            effect_id::ABILITYACTIVATE,
            window.sql_filter()
        );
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
                    "Player" if is_off_gcd(ids[i]) || is_defensive_ability(ids[i]) => &mut players,
                    "Npc" if is_boss(classes[i]) => &mut bosses,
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
        Ok((players, bosses))
    }
}
