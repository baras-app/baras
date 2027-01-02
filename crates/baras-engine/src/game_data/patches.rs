//! Game patch and server lookups for the History tab.
//!
//! The combat log does not carry the patch version (its `<v7.0.0b>` tag is
//! the log format, unchanged since 7.0), so the version is derived from the
//! log date, against `baras_types::history::PATCHES`.

use std::sync::LazyLock;

use baras_types::history::PATCHES;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

const STAMP: &str = "%Y-%m-%dT%H:%M";

/// Patch starts in this machine's local time, comparable as text with log timestamps
static STARTS: LazyLock<Vec<(String, &'static str)>> = LazyLock::new(|| {
    let here = TimeZone::system();
    PATCHES
        .iter()
        .map(|(start, v)| {
            let local = DateTime::strptime(STAMP, start)
                .and_then(|utc| TimeZone::UTC.to_timestamp(utc))
                .map(|at| here.to_datetime(at).strftime(STAMP).to_string())
                .unwrap_or_else(|_| start.to_string());
            (local, *v)
        })
        .collect()
});

/// Patch live at a local ISO timestamp (`YYYY-MM-DDTHH:MM…`, as logs carry); empty before 7.0
pub fn game_version_at(local: &str) -> &'static str {
    STARTS
        .iter()
        .rev()
        .find(|(start, _)| local >= start.as_str())
        .map_or("", |(_, v)| v)
}

/// Parsely rates against current-patch tables only, so older pulls get no percentiles
pub fn is_live_patch(local: &str) -> bool {
    STARTS.last().is_some_and(|(start, _)| local >= start.as_str())
}

/// Server codes from the AreaEntered trailer. An unknown code is shown as-is
/// until someone logs on it and reports it.
const SERVERS: &[(&str, &str)] = &[
    ("he3000", "Star Forge"),
    ("he3001", "Satele Shan"),
    ("he4000", "Darth Malgus"),
    ("he4001", "Tulak Hord"),
    ("he4002", "The Leviathan"),
    ("he8000", "Shae Vizla"),
    ("he600", "PTS"),
    ("he605", "PTS"),
];

/// Display name for a server code, e.g. `he3000` → "Star Forge". Unknown
/// codes come back unchanged (still identifies the server, just not by name).
pub fn server_name(code: &str) -> &str {
    SERVERS.iter().find(|(c, _)| *c == code).map_or(code, |(_, name)| name)
}
