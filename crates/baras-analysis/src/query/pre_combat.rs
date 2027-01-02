//! The seconds before a pull, for views that show how it started (combat log,
//! rotation). Aggregates never use these rows: they stay bounded to combat.

use super::*;

/// Seconds before the pull included
const PRE_COMBAT_SECS: f32 = 10.0;

/// `log` table: the encounter's rows, with pre-combat rows (stored without a
/// combat time) given a negative time from the pull start. The start is
/// `timestamp - combat_time` of the in-combat rows; grace rows have capped
/// times, so MIN picks the real start.
pub(super) const LOG_CTE: &str = "WITH pull AS (\
        SELECT MIN(CAST(timestamp AS BIGINT) - CAST(combat_time_secs * 1000 AS BIGINT)) AS start_ms \
        FROM events WHERE combat_time_secs IS NOT NULL), \
    log AS (\
        SELECT * EXCEPT (combat_time_secs), CAST(COALESCE(combat_time_secs, \
            (CAST(timestamp AS BIGINT) - pull.start_ms) / 1000.0) AS FLOAT) AS combat_time_secs \
        FROM events CROSS JOIN pull)";

/// Time condition on `log`: a range from the pull start (or none) reaches back
/// into the pre-combat seconds
pub(super) fn pre_combat_time_filter(time_range: Option<&TimeRange>) -> String {
    match time_range {
        Some(tr) if tr.start > 0.0 => tr.sql_filter(),
        Some(tr) => TimeRange::new(-PRE_COMBAT_SECS, tr.end).sql_filter(),
        None => format!("combat_time_secs >= {}", -PRE_COMBAT_SECS),
    }
}
