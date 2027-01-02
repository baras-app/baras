//! The game locks a boss once you kill it, and every boss before it in the
//! operation, until the next reset: weekly (Tuesday) for Veteran and Master,
//! daily for Story, both at the configured UTC hour. Log timestamps are local
//! time, so kills are shifted by the machine's UTC offset before comparing.

use hashbrown::HashMap;
use jiff::civil::Weekday;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

use baras_types::characters::{Lockout, ManualLock, operation_key};
use baras_types::history::PullRow;
use baras_types::{Tier, difficulty_parts};

use baras_engine::facts::AreaCatalog;

const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 24 * HOUR_MS;

pub(crate) fn now_utc_ms() -> i64 {
    Timestamp::now().as_millisecond()
}

pub(crate) fn to_utc_ms(local_ms: i64) -> i64 {
    local_ms - i64::from(ZonedDateTime::now().offset().seconds()) * 1000
}

/// First reset strictly after `after_ms` (true UTC): Tuesday at `hour` UTC for weekly, daily otherwise.
pub(crate) fn next_reset(after_ms: i64, weekly: bool, hour: u8) -> i64 {
    let midnight = after_ms.div_euclid(DAY_MS) * DAY_MS;
    let at = midnight + i64::from(hour.min(23)) * HOUR_MS;
    let (ahead, period) = if weekly {
        let today = TimeZone::UTC.to_datetime(Timestamp::from_millisecond(after_ms).unwrap_or_default());
        (i64::from(today.weekday().until(Weekday::Tuesday)), 7)
    } else {
        (0, 1)
    };
    let reset = at + ahead * DAY_MS;
    if reset <= after_ms {
        reset + period * DAY_MS
    } else {
        reset
    }
}

pub(crate) fn last_weekly_reset(now_ms: i64, hour: u8) -> i64 {
    next_reset(now_ms, true, hour) - 7 * DAY_MS
}

struct Group {
    operation: String,
    area_id: i64,
    tier: Option<Tier>,
    size: u8,
    kills: Vec<String>,
    expires_ms: i64,
    manual: bool,
}

type Groups = HashMap<(String, Option<Tier>), Group>;

fn touch<'g>(
    groups: &'g mut Groups,
    operation: &str,
    area_id: i64,
    tier: Option<Tier>,
    size: u8,
    at_ms: i64,
    hour: u8,
    now_ms: i64,
) -> Option<&'g mut Group> {
    let expires = next_reset(at_ms, tier.is_none_or(Tier::locks_for_a_week), hour);
    if expires <= now_ms {
        return None;
    }
    let g = groups
        .entry((operation_key(area_id, operation), tier))
        .or_insert(Group {
            operation: operation.to_string(),
            area_id,
            tier,
            size,
            kills: Vec::new(),
            expires_ms: expires,
            manual: false,
        });
    g.expires_ms = g.expires_ms.max(expires);
    if g.area_id == 0 {
        g.area_id = area_id;
    }
    Some(g)
}

/// Only operation kills count; an expired window contributes nothing.
pub(crate) fn lockouts(
    rows: &[&PullRow],
    manual: &[ManualLock],
    catalog: &AreaCatalog,
    hour: u8,
    now_ms: i64,
) -> Vec<Lockout> {
    let mut groups = Groups::new();
    let mut sorted: Vec<&&PullRow> = rows.iter().filter(|r| r.is_operation && r.success).collect();
    sorted.sort_by_key(|r| r.start_ms);
    for r in sorted {
        let killed_at = to_utc_ms(r.start_ms + r.duration_seconds * 1000);
        let (tier, size) = difficulty_parts(&r.difficulty);
        if let Some(g) = touch(
            &mut groups,
            &r.operation,
            r.area_id,
            tier,
            size,
            killed_at,
            hour,
            now_ms,
        ) {
            g.size = size;
            if !g.kills.contains(&r.boss) {
                g.kills.push(r.boss.clone());
            }
        }
    }
    for m in manual {
        if let Some(g) = touch(
            &mut groups,
            &m.operation,
            m.area_id,
            Tier::from_name(&m.tier),
            8,
            m.marked_ms,
            hour,
            now_ms,
        ) {
            g.manual = true;
        }
    }

    let mut out: Vec<Lockout> = groups
        .into_values()
        .map(|g| {
            let order: Vec<String> = catalog
                .area(g.area_id)
                .map(|a| a.bosses_at(g.tier, g.size).map(|b| b.name.clone()).collect())
                .unwrap_or_default();
            let locked = if g.manual {
                if order.is_empty() {
                    vec!["All bosses".to_string()]
                } else {
                    order.clone()
                }
            } else if order.is_empty() {
                g.kills
            } else {
                // Furthest kill in operation order locks everything before it
                let furthest = g.kills.iter().filter_map(|k| order.iter().position(|b| b == k)).max();
                furthest.map_or(g.kills, |i| order[..=i].to_vec())
            };
            Lockout {
                operation: g.operation,
                area_id: g.area_id,
                tier: g.tier.map_or("", Tier::name).to_string(),
                locked,
                total: order.len() as u8,
                expires_ms: g.expires_ms,
                manual: g.manual,
            }
        })
        .filter(|l| !l.locked.is_empty())
        .collect();
    out.sort_by(|a, b| {
        a.expires_ms
            .cmp(&b.expires_ms)
            .then_with(|| a.operation.cmp(&b.operation))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(iso: &str) -> i64 {
        baras_types::history::iso_to_ms(iso).unwrap()
    }

    #[test]
    fn weekly_reset_lands_on_next_tuesday_at_hour() {
        assert_eq!(
            next_reset(ms("2026-11-05T20:00:00"), true, 12),
            ms("2026-11-10T12:00:00")
        );
        // A kill on Tuesday before the hour resets the same day
        assert_eq!(
            next_reset(ms("2026-11-10T03:00:00"), true, 12),
            ms("2026-11-10T12:00:00")
        );
        assert_eq!(
            next_reset(ms("2026-11-10T12:00:00"), true, 12),
            ms("2026-11-17T12:00:00")
        );
    }

    #[test]
    fn daily_reset_is_next_hour_mark() {
        assert_eq!(
            next_reset(ms("2026-11-05T11:59:00"), false, 12),
            ms("2026-11-05T12:00:00")
        );
        assert_eq!(
            next_reset(ms("2026-11-05T12:00:00"), false, 12),
            ms("2026-11-06T12:00:00")
        );
    }
}
