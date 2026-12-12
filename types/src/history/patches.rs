//! Game patch start dates, shared by core (version of a log) and the
//! History views (patch boundaries). Keep sorted ascending.

/// `(start, version)`, ascending. Dates from the official patch notes.
/// A start is a local `YYYY-MM-DD`, or a UTC `YYYY-MM-DDTHH:MM` when the hour
/// matters: the start of the maintenance that deploys the patch (nobody logs
/// during the downtime, so anything after it is the new patch).
pub const PATCHES: &[(&str, &str)] = &[
    ("2022-02-15", "7.0"),
    ("2022-08-02", "7.1"),
    ("2022-12-13", "7.2"),
    ("2023-06-13", "7.3"),
    ("2023-12-12", "7.4"),
    ("2024-05-29", "7.5"),
    ("2024-12-10", "7.6"),
    ("2025-05-28", "7.7"),
    ("2025-12-09", "7.8"),
    ("2026-06-02", "7.9"),
    // RELEASE BLOCKER: 13:00 UTC is a guess at the 8.0 maintenance start. Set the hour from the
    // official maintenance announcement before the next release goes out.
    ("2026-12-15T13:00", "8.0"),
];
