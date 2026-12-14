//! Death recap query — summarizes the final seconds before a player death.

use std::collections::HashMap;

use super::*;
use crate::game_data::{defense_type, effect_id, effect_type_id, is_defensive_effect};

/// Lookback from the death event.
const WINDOW_SECS: f32 = 15.0;
/// Included after the death event — killing damage is often logged after death.
const TRAILING_SECS: f32 = 3.0;
/// Ledger and killing-blow name for a fall
pub(super) const FALL_NAME: &str = "Falling Damage";
/// A hit logged this soon after an otherwise unexplained death killed: lava and
/// acid ticks land on the death's instant with the HP from before it
const SAME_INSTANT_SECS: f32 = 0.1;
/// Maximum entries returned in the event ledger.
const MAX_LEDGER_EVENTS: usize = 80;
/// Maximum HP samples returned for the sparkline.
const MAX_HP_POINTS: usize = 200;
/// Maximum effects returned.
const MAX_EFFECTS: usize = 60;
/// An effect ending this close to the death counts as up when it happened:
/// the death strips effects on the same timestamp.
const DEATH_SLACK_SECS: f32 = 0.1;

/// One (effect, source) on the player, rebuilt from its apply/remove events.
struct EffectAcc {
    effect_name: String,
    ability_id: i64,
    source_name: String,
    from_npc: bool,
    stacks: i32,
    /// (time, stacks) whenever the count changed, a fresh application included
    changes: Vec<(f32, i32)>,
    open: Option<f32>,
    /// Up since before combat: its remove came with no apply
    pre_combat: bool,
    windows: Vec<(f32, f32)>,
}

/// A classified event row from the recap window query.
struct RecapRow {
    time_secs: f32,
    target_name: String,
    source_name: String,
    source_id: i64,
    ability_name: String,
    ability_id: i64,
    effect_id: i64,
    dmg_effective: i32,
    dmg_absorbed: i32,
    is_crit: bool,
    dmg_type: String,
    defense_type_id: i64,
    heal_effective: i32,
    hp: i32,
    max_hp: i32,
    phase_name: String,
    source_is_npc: bool,
}

impl RecapRow {
    fn hp_pct(&self) -> Option<f32> {
        (self.max_hp > 0).then(|| self.hp as f32 * 100.0 / self.max_hp as f32)
    }

    /// A hit, or a fall (which stays out of the damage-taken totals)
    fn is_damage(&self) -> bool {
        matches!(self.effect_id, effect_id::DAMAGE | effect_id::FALLING_DAMAGE)
    }

    fn is_avoided(&self) -> bool {
        matches!(
            self.defense_type_id,
            defense_type::MISS
                | defense_type::PARRY
                | defense_type::DODGE
                | defense_type::DEFLECT
                | defense_type::RESIST
                | defense_type::IMMUNE
                | defense_type::COVER
        )
    }
}

impl EncounterQuery<'_> {
    /// Build a death recap for one player death.
    ///
    /// Covers the final [`WINDOW_SECS`] before the death plus
    /// [`TRAILING_SECS`] after it (killing damage is often logged after the
    /// death event). The ledger holds damage/heal/death events; effects on
    /// the player come from a second pass over the whole fight, since one
    /// applied long before the window can still be up at the death.
    pub async fn query_death_recap(
        &self,
        player_name: &str,
        death_time_secs: f32,
        pull: RecapPull,
    ) -> Result<DeathRecap, String> {
        let (from, to) = fetch_bounds(death_time_secs);
        let rows = self
            .recap_rows(&format!("'{}'", sql_escape(player_name)), from, to)
            .await?;
        let mut recap = build_recap(player_name, death_time_secs, rows);
        if recap.killing_blow.is_none() {
            let deaths = self.death_times().await?;
            (recap.killing_blow, recap.stuck) = self
                .unexplained(player_name, recap.death_time_secs, pull, &deaths)
                .await?;
        }
        recap.effects = self
            .recap_effects(player_name, recap.window_start_secs, recap.death_time_secs)
            .await?;
        recap.defensives = self.recap_defensives(player_name, recap.death_time_secs).await?;
        Ok(recap)
    }

    /// The killing blow of each (player, death time) and whether a death
    /// nothing explains is a /stuck, as that death's recap finds them
    pub async fn query_killing_blows(
        &self,
        deaths: &[(&str, f32)],
        pull: RecapPull,
    ) -> Result<Vec<(Option<DeathRecapKillingBlow>, Option<StuckVerdict>)>, String> {
        if deaths.is_empty() {
            return Ok(Vec::new());
        }
        let mut names: Vec<String> = deaths.iter().map(|(n, _)| format!("'{}'", sql_escape(n))).collect();
        names.sort_unstable();
        names.dedup();
        let bounds = deaths.iter().map(|(_, t)| fetch_bounds(*t));
        let from = bounds.clone().map(|b| b.0).fold(f32::MAX, f32::min);
        let to = bounds.map(|b| b.1).fold(f32::MIN, f32::max);
        let rows = self.recap_rows(&names.join(","), from, to).await?;
        let mut out = Vec::with_capacity(deaths.len());
        let mut all_deaths = None;
        for &(name, requested) in deaths {
            let (from, to) = fetch_bounds(requested);
            // The rows that death's own recap query would fetch
            let mine = || {
                rows.iter()
                    .filter(move |r| r.target_name == name && r.time_secs >= from && r.time_secs <= to)
            };
            let death_time = nearest_death(mine(), requested).map_or(requested, |r| r.time_secs);
            let verdict = match killing_blow(mine(), death_time) {
                Some(kb) => (Some(kb), None),
                None => {
                    if all_deaths.is_none() {
                        all_deaths = Some(self.death_times().await?);
                    }
                    let all = all_deaths.as_deref().unwrap_or_default();
                    self.unexplained(name, death_time, pull, all).await?
                }
            };
            out.push(verdict);
        }
        Ok(out)
    }

    /// Damage, heal and death rows on `names` (quoted SQL list), plus their
    /// falls, between `from` and `to`, in log order. A fall is logged with the
    /// player as source and no target: its row is turned around so the player
    /// reads as the target, with the amount as effective damage.
    async fn recap_rows(&self, names: &str, from: f32, to: f32) -> Result<Vec<RecapRow>, String> {
        let (damage, heal, death, fall) = (
            effect_id::DAMAGE,
            effect_id::HEAL,
            effect_id::DEATH,
            effect_id::FALLING_DAMAGE,
        );
        let sql = format!(
            r#"
            SELECT
                combat_time_secs,
                CASE WHEN effect_id = {fall} THEN '' ELSE source_name END,
                CASE WHEN effect_id = {fall} THEN 0 ELSE source_id END,
                CASE WHEN effect_id = {fall} THEN '{FALL_NAME}' ELSE ability_name END,
                effect_id,
                CASE WHEN effect_id = {fall} THEN CAST(resource_amount AS INT) ELSE dmg_effective END,
                dmg_absorbed,
                is_crit,
                dmg_type,
                defense_type_id,
                heal_effective,
                CASE WHEN effect_id = {fall} THEN source_hp ELSE target_hp END,
                CASE WHEN effect_id = {fall} THEN source_max_hp ELSE target_max_hp END,
                COALESCE(phase_name, '') AS phase_name,
                ability_id,
                CASE WHEN effect_id = {fall} THEN source_name ELSE target_name END,
                source_entity_type = 'Npc'
            FROM events
            WHERE ((target_name IN ({names}) AND effect_id IN ({damage}, {heal}, {death}))
                OR (source_name IN ({names}) AND effect_id = {fall}))
              AND combat_time_secs IS NOT NULL
              AND combat_time_secs >= {from}
              AND combat_time_secs <= {to}
            ORDER BY combat_time_secs ASC, line_number ASC
            "#,
        );

        let batches = self.sql(&sql).await?;
        let mut rows = Vec::new();
        for batch in &batches {
            let times = col_f32(batch, 0)?;
            let sources = col_strings(batch, 1)?;
            let source_ids = col_i64(batch, 2)?;
            let abilities = col_strings(batch, 3)?;
            let effect_ids = col_i64(batch, 4)?;
            let dmg_eff = col_i32(batch, 5)?;
            let dmg_abs = col_i32(batch, 6)?;
            let crits = col_bool(batch, 7)?;
            let dmg_types = col_strings(batch, 8)?;
            let def_types = col_i64(batch, 9)?;
            let heal_eff = col_i32(batch, 10)?;
            let hps = col_i32(batch, 11)?;
            let max_hps = col_i32(batch, 12)?;
            let phases = col_strings(batch, 13)?;
            let ability_ids = col_i64(batch, 14)?;
            let targets = col_strings(batch, 15)?;
            let npc_sources = col_bool(batch, 16)?;

            for i in 0..batch.num_rows() {
                rows.push(RecapRow {
                    time_secs: times[i],
                    target_name: targets[i].clone(),
                    source_name: sources[i].clone(),
                    source_id: source_ids[i],
                    ability_name: abilities[i].clone(),
                    ability_id: ability_ids[i],
                    effect_id: effect_ids[i],
                    dmg_effective: dmg_eff[i],
                    dmg_absorbed: dmg_abs[i],
                    is_crit: crits[i],
                    dmg_type: dmg_types[i].clone(),
                    defense_type_id: def_types[i],
                    heal_effective: heal_eff[i],
                    hp: hps[i],
                    max_hp: max_hps[i],
                    phase_name: phases[i].clone(),
                    source_is_npc: npc_sources[i],
                });
            }
        }
        Ok(rows)
    }

    /// Effects on the player overlapping `[window_start, death_time]`.
    ///
    /// Windows follow the uptime tab's rules: an apply opens one unless one
    /// is open (a refresh), a remove closes it, and a remove with nothing
    /// open means it was up when the fight began. Player-applied effects up
    /// since before combat are left out: those are stims and class buffs.
    async fn recap_effects(
        &self,
        player_name: &str,
        window_start: f32,
        death_time: f32,
    ) -> Result<Vec<DeathRecapEffect>, String> {
        let sql = format!(
            "SELECT effect_id, source_id, effect_name, ability_id, source_name,
                    source_entity_type, effect_type_id, charges,
                    CAST(COALESCE(combat_time_secs, 0.0) AS REAL)
             FROM events
             WHERE target_name = '{}'
               AND effect_type_id IN ({}, {}, {})
               AND effect_id NOT IN ({}, {})
               AND effect_name <> ''
               AND COALESCE(combat_time_secs, 0.0) <= {}
             ORDER BY line_number",
            sql_escape(player_name),
            effect_type_id::APPLYEFFECT,
            effect_type_id::REMOVEEFFECT,
            effect_type_id::MODIFYCHARGES,
            effect_id::DAMAGE,
            effect_id::HEAL,
            death_time + DEATH_SLACK_SECS,
        );

        let mut accs: HashMap<(i64, i64), EffectAcc> = HashMap::new();
        for batch in &self.sql(&sql).await? {
            let effect_ids = col_i64(batch, 0)?;
            let source_ids = col_i64(batch, 1)?;
            let effect_names = col_strings(batch, 2)?;
            let ability_ids = col_i64(batch, 3)?;
            let source_names = col_strings(batch, 4)?;
            let source_types = col_strings(batch, 5)?;
            let kinds = col_i64(batch, 6)?;
            let charges = col_i32(batch, 7)?;
            let times = col_f32(batch, 8)?;

            for i in 0..batch.num_rows() {
                let key = (effect_ids[i], source_ids[i]);
                let seen = accs.contains_key(&key);
                let acc = accs.entry(key).or_insert_with(|| EffectAcc {
                    effect_name: effect_names[i].clone(),
                    ability_id: 0,
                    source_name: source_names[i].clone(),
                    from_npc: !matches!(source_types[i].as_str(), "Player" | "Companion"),
                    stacks: 1,
                    changes: Vec::new(),
                    open: None,
                    pre_combat: false,
                    windows: Vec::new(),
                });
                let t = times[i];
                if kinds[i] == effect_type_id::REMOVEEFFECT {
                    match acc.open.take() {
                        Some(from) => acc.windows.push((from, t)),
                        None if !seen => {
                            acc.pre_combat = true;
                            acc.windows.push((0.0, t));
                        }
                        None => {}
                    }
                    continue;
                }
                if kinds[i] == effect_type_id::APPLYEFFECT {
                    if acc.ability_id == 0 {
                        acc.ability_id = ability_ids[i];
                    }
                    if acc.open.is_none() {
                        acc.open = Some(t);
                        acc.stacks = 1;
                        acc.changes.push((t, 1));
                    }
                } else if acc.open.is_none() {
                    // Stacks changing on an effect never applied: up since before combat
                    acc.pre_combat |= !seen;
                    acc.open = Some(if seen { t } else { 0.0 });
                }
                if charges[i] > 0 && charges[i] != acc.stacks {
                    acc.stacks = charges[i];
                    // An apply and its stack count share a timestamp: one change
                    match acc.changes.last_mut() {
                        Some(last) if last.0 == t => last.1 = charges[i],
                        _ => acc.changes.push((t, charges[i])),
                    }
                }
            }
        }

        let mut out: Vec<DeathRecapEffect> = accs
            .into_iter()
            .filter_map(|((effect_id, _), mut acc)| {
                if let Some(from) = acc.open {
                    acc.windows.push((from, death_time));
                }
                let buff_since_pull = acc.pre_combat && !acc.from_npc;
                let windows: Vec<(f32, f32)> = acc
                    .windows
                    .into_iter()
                    .filter(|&(a, b)| b >= window_start && a <= death_time && !(buff_since_pull && a == 0.0))
                    // Dying re-applies the player's own passives on the same timestamp
                    .filter(|&(a, _)| acc.from_npc || a < death_time - DEATH_SLACK_SECS)
                    .map(|(a, b)| (a, b.min(death_time)))
                    .collect();
                let mut stack_changes = acc.changes;
                if stack_changes.iter().all(|&(_, n)| n <= 1) {
                    stack_changes.clear();
                }
                let from = stack_changes.iter().rposition(|&(t, _)| t <= window_start).unwrap_or(0);
                stack_changes.drain(..from);
                let active_at_death = windows.last().is_some_and(|&(_, b)| b >= death_time - DEATH_SLACK_SECS);
                (!windows.is_empty()).then_some(DeathRecapEffect {
                    effect_id,
                    effect_name: acc.effect_name,
                    ability_id: acc.ability_id,
                    source_name: acc.source_name,
                    from_npc: acc.from_npc,
                    stacks: acc.stacks,
                    windows,
                    stack_changes,
                    active_at_death,
                    is_defensive: is_defensive_effect(effect_id),
                })
            })
            .collect();
        out.sort_by(|a, b| {
            (!a.from_npc, !a.active_at_death)
                .cmp(&(!b.from_npc, !b.active_at_death))
                .then(a.windows[0].0.total_cmp(&b.windows[0].0))
                .then_with(|| a.effect_name.cmp(&b.effect_name))
        });
        out.truncate(MAX_EFFECTS);
        Ok(out)
    }
}

/// What a recap of the death near `death_time_secs` fetches: a margin
/// around its window, since the actual death event may sit a little off
fn fetch_bounds(death_time_secs: f32) -> (f32, f32) {
    (
        (death_time_secs - WINDOW_SECS - 0.5).max(0.0),
        death_time_secs + TRAILING_SECS + 0.5,
    )
}

/// The recap's window around the resolved death
fn recap_window(death_time: f32) -> (f32, f32) {
    ((death_time - WINDOW_SECS).max(0.0), death_time + TRAILING_SECS)
}

/// The actual death event closest to the requested time
fn nearest_death<'a>(rows: impl IntoIterator<Item = &'a RecapRow>, requested: f32) -> Option<&'a RecapRow> {
    rows.into_iter()
        .filter(|r| r.effect_id == effect_id::DEATH)
        .min_by(|a, b| {
            let da = (a.time_secs - requested).abs();
            let db = (b.time_secs - requested).abs();
            da.total_cmp(&db)
        })
}

/// First hit inside the recap window that zeroed HP is the true killing blow;
/// last damaging hit is the fallback when no zero-HP sample exists. With
/// neither, an NPC named on the death line itself (an instant kill that logs
/// no damage) is the answer; otherwise the death stays unknown (e.g. /stuck).
/// Between those two, a hit on the death's own instant wins whatever HP it shows
fn killing_blow<'a>(rows: impl IntoIterator<Item = &'a RecapRow>, death_time: f32) -> Option<DeathRecapKillingBlow> {
    let (window_start, window_end) = recap_window(death_time);
    let (mut zeroed, mut last, mut same_instant, mut npc_death) = (None, None, None, None);
    let mut last_hp: Option<i32> = None;
    for r in rows {
        if r.effect_id == effect_id::DEATH && r.time_secs == death_time && r.source_is_npc {
            npc_death = Some(DeathRecapKillingBlow {
                ability_name: r.source_name.clone(),
                source_name: String::new(),
                amount: 0,
                overkill: 0,
                is_crit: false,
                damage_type: String::new(),
                no_damage: true,
            });
        }
        if r.time_secs < window_start || r.time_secs > window_end {
            continue;
        }
        if r.is_damage() && r.dmg_effective > 0 {
            let kb = DeathRecapKillingBlow {
                ability_name: r.ability_name.clone(),
                // Lava and acid ticks credit the victim: no source to show
                source_name: if r.source_name == r.target_name {
                    String::new()
                } else {
                    r.source_name.clone()
                },
                amount: r.dmg_effective,
                overkill: last_hp.map(|hp| (r.dmg_effective - hp).max(0)).unwrap_or(0),
                is_crit: r.is_crit,
                damage_type: r.dmg_type.clone(),
                no_damage: false,
            };
            if same_instant.is_none() && (0.0..=SAME_INSTANT_SECS).contains(&(r.time_secs - death_time)) {
                same_instant = Some(DeathRecapKillingBlow {
                    overkill: 0,
                    ..kb.clone()
                });
            }
            if r.max_hp > 0 && r.hp == 0 {
                // Recorded HP hitting 0 — the definitive killing blow
                if zeroed.is_none() {
                    zeroed = Some(kb);
                }
            } else if r.max_hp == 0 && last_hp.is_none_or(|hp| r.dmg_effective >= hp) {
                // Post-hit HP unknown — plausible killer only if the damage
                // could have exceeded the last known remaining HP. A hit the
                // player demonstrably survived (post-hit HP > 0) never
                // qualifies
                last = Some(kb);
            }
        }
        if r.max_hp > 0 {
            last_hp = Some(r.hp);
        }
    }
    zeroed.or(last).or(same_instant).or(npc_death)
}

/// Assemble the recap from classified rows (pure aggregation, no I/O).
fn build_recap(player_name: &str, requested_death_time: f32, rows: Vec<RecapRow>) -> DeathRecap {
    let death = nearest_death(&rows, requested_death_time);
    let death_time = death.map(|r| r.time_secs).unwrap_or(requested_death_time);
    let phase_name = death.map(|r| r.phase_name.clone()).filter(|p| !p.is_empty());

    let (window_start, window_end) = recap_window(death_time);

    // Keyed by source instance id so same-named NPC spawns stay separate
    let mut damage_map: HashMap<i64, DeathRecapDamageSource> = HashMap::new();
    let mut heal_map: HashMap<i64, DeathRecapHealSource> = HashMap::new();
    let mut damage_total = 0i64;
    let mut absorbed_total = 0i64;
    let mut healing_total = 0i64;
    let mut last_hp_pct: Option<f32> = None;
    let mut hp_timeline = Vec::new();
    let mut events = Vec::new();

    for r in &rows {
        if r.time_secs < window_start || r.time_secs > window_end {
            continue;
        }

        let (kind, value, absorbed) = if r.effect_id == effect_id::DAMAGE {
            let src = damage_map.entry(r.source_id).or_insert_with(|| DeathRecapDamageSource {
                source_name: r.source_name.clone(),
                source_id: r.source_id,
                hits: 0,
                crits: 0,
                total: 0,
                max_hit: 0,
                absorbed: 0,
                abilities: Vec::new(),
            });
            src.hits += 1;
            src.crits += r.is_crit as u32;
            src.total += r.dmg_effective as i64;
            src.max_hit = src.max_hit.max(r.dmg_effective);
            src.absorbed += r.dmg_absorbed as i64;
            let row = find_or_push(
                &mut src.abilities,
                |a| a.ability_name == r.ability_name,
                || DeathRecapDamageRow {
                    ability_name: r.ability_name.clone(),
                    ability_id: r.ability_id,
                    hits: 0,
                    crits: 0,
                    total: 0,
                    max_hit: 0,
                    absorbed: 0,
                    damage_type: String::new(),
                },
            );
            if row.damage_type.is_empty() && !r.dmg_type.is_empty() {
                row.damage_type = r.dmg_type.clone();
            }
            row.hits += 1;
            row.crits += r.is_crit as u32;
            row.total += r.dmg_effective as i64;
            row.max_hit = row.max_hit.max(r.dmg_effective);
            row.absorbed += r.dmg_absorbed as i64;
            damage_total += r.dmg_effective as i64;
            absorbed_total += r.dmg_absorbed as i64;
            (DeathRecapEventKind::Damage, r.dmg_effective, r.dmg_absorbed)
        } else if r.effect_id == effect_id::FALLING_DAMAGE {
            (DeathRecapEventKind::Damage, r.dmg_effective, 0)
        } else if r.effect_id == effect_id::HEAL {
            let src = heal_map.entry(r.source_id).or_insert_with(|| DeathRecapHealSource {
                source_name: r.source_name.clone(),
                source_id: r.source_id,
                casts: 0,
                effective: 0,
                abilities: Vec::new(),
            });
            src.casts += 1;
            src.effective += r.heal_effective as i64;
            let row = find_or_push(
                &mut src.abilities,
                |a| a.ability_name == r.ability_name,
                || DeathRecapHealRow {
                    ability_name: r.ability_name.clone(),
                    ability_id: r.ability_id,
                    casts: 0,
                    effective: 0,
                },
            );
            row.casts += 1;
            row.effective += r.heal_effective as i64;
            healing_total += r.heal_effective as i64;
            (DeathRecapEventKind::Heal, r.heal_effective, 0)
        } else if r.effect_id == effect_id::DEATH {
            (DeathRecapEventKind::Death, 0, 0)
        } else {
            continue;
        };

        if let Some(pct) = r.hp_pct() {
            last_hp_pct = Some(pct);
            // Sparkline ends at the death event; trailing samples are all 0
            if r.time_secs <= death_time {
                hp_timeline.push(DeathRecapHpPoint {
                    time_secs: r.time_secs,
                    hp_pct: pct,
                });
            }
        }

        events.push(DeathRecapEvent {
            time_secs: r.time_secs,
            kind,
            source_name: r.source_name.clone(),
            ability_name: r.ability_name.clone(),
            ability_id: if kind == DeathRecapEventKind::Death {
                0
            } else {
                r.ability_id
            },
            value,
            absorbed,
            is_crit: r.is_crit && kind == DeathRecapEventKind::Damage,
            avoided: kind == DeathRecapEventKind::Damage && r.is_avoided(),
            damage_type: if kind == DeathRecapEventKind::Damage {
                r.dmg_type.clone()
            } else {
                String::new()
            },
            hp_pct: last_hp_pct.unwrap_or(0.0),
        });
    }

    // Final 0% point at the moment of death
    hp_timeline.push(DeathRecapHpPoint {
        time_secs: death_time,
        hp_pct: 0.0,
    });
    downsample(&mut hp_timeline);

    let mut damage_rows: Vec<_> = damage_map.into_values().collect();
    damage_rows.sort_by_key(|x| std::cmp::Reverse(x.total));
    for src in &mut damage_rows {
        src.abilities.sort_by_key(|x| std::cmp::Reverse(x.total));
    }
    let mut healing_rows: Vec<_> = heal_map.into_values().collect();
    healing_rows.sort_by_key(|x| std::cmp::Reverse(x.effective));
    for src in &mut healing_rows {
        src.abilities.sort_by_key(|x| std::cmp::Reverse(x.effective));
    }

    if events.len() > MAX_LEDGER_EVENTS {
        events.drain(..events.len() - MAX_LEDGER_EVENTS);
    }

    DeathRecap {
        player_name: player_name.to_string(),
        death_time_secs: death_time,
        window_start_secs: window_start,
        phase_name,
        killing_blow: killing_blow(&rows, death_time),
        damage_total,
        absorbed_total,
        healing_total,
        hp_timeline,
        damage_rows,
        healing_rows,
        events,
        effects: Vec::new(),
        defensives: Vec::new(),
        stuck: None,
    }
}

/// Find the first element matching `pred`, pushing a new one if absent.
/// Linear scan — ability lists per source are tiny in a 15s window.
fn find_or_push<T>(items: &mut Vec<T>, pred: impl Fn(&T) -> bool, make: impl FnOnce() -> T) -> &mut T {
    let idx = items.iter().position(pred).unwrap_or_else(|| {
        items.push(make());
        items.len() - 1
    });
    &mut items[idx]
}

/// Cap sparkline points by striding, always keeping first and last.
fn downsample(points: &mut Vec<DeathRecapHpPoint>) {
    if points.len() <= MAX_HP_POINTS {
        return;
    }
    let stride = points.len().div_ceil(MAX_HP_POINTS);
    let last = *points.last().unwrap();
    let mut kept: Vec<_> = points.iter().copied().step_by(stride).collect();
    if kept.last() != Some(&last) {
        kept.push(last);
    }
    *points = kept;
}
