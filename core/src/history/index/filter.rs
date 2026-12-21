//! The History toolbar filter, applied to pulls and to runs. Both share the
//! character, spec, difficulty, server, patch and date checks; role and
//! discipline are the ones the logging character played.

use baras_types::history::{PullFilter, PullRow, RunSummary, difficulty_parts, keeps};

/// What every filtered item carries, borrowed from a pull or a run
struct Keys<'a> {
    character: &'a str,
    role: Option<&'a str>,
    discipline: Option<&'a String>,
    tier: &'a str,
    group_size: u8,
    is_flashpoint: bool,
    server: &'a str,
    game_version: &'a str,
    /// ISO timestamp; compared by its day
    started: &'a str,
}

impl Keys<'_> {
    fn pass(&self, f: &PullFilter) -> bool {
        // ISO timestamps compare lexicographically, so day bounds need no parsing
        let day = self.started.get(..10).unwrap_or(self.started);
        keeps(&f.characters, self.character)
            && (f.role.is_empty() || self.role == Some(f.role.as_str()))
            && (f.disciplines.is_empty() || self.discipline.is_some_and(|d| f.disciplines.contains(d)))
            && (f.tier.is_empty() || self.tier == f.tier)
            // Group size is an operations thing
            && (f.group_size.is_empty() || self.is_flashpoint || self.group_size.to_string() == f.group_size)
            && keeps(&f.servers, self.server)
            && keeps(&f.game_versions, self.game_version)
            && (f.date_from.is_empty() || day >= f.date_from.as_str())
            && (f.date_to.is_empty() || day <= f.date_to.as_str())
    }
}

pub(super) fn pull_matches(r: &PullRow, f: &PullFilter) -> bool {
    let (tier, group_size) = difficulty_parts(&r.difficulty);
    let keys = Keys {
        character: &r.character,
        role: r.role.as_deref(),
        discipline: r.discipline.as_ref(),
        tier,
        group_size,
        is_flashpoint: r.is_flashpoint,
        server: &r.server,
        game_version: &r.game_version,
        started: &r.timestamp,
    };
    keys.pass(f) && (!f.kills_only || r.success) && r.duration_seconds >= i64::from(f.min_pull_secs)
}

/// "Kills only" means cleared runs here
pub(super) fn run_matches(run: &RunSummary, f: &PullFilter) -> bool {
    let keys = Keys {
        character: &run.character,
        role: run.role.as_deref(),
        discipline: run.discipline.as_ref(),
        tier: &run.tier,
        group_size: run.group_size,
        is_flashpoint: run.is_flashpoint,
        server: &run.server,
        game_version: &run.game_version,
        started: &run.started,
    };
    keys.pass(f)
        && (f.flashpoints || !run.is_flashpoint)
        && (!f.kills_only || run.cleared)
        && (!f.timed_only || run.timer.achieved == Some(true))
        && (f.show_hidden || !run.hidden)
        && (f.tags.is_empty() || f.tags.iter().any(|t| run.tags.contains(t)))
}
