use std::path::Path;

use super::{AreaResume, Encounters, Engine, TimerScope};
use crate::fight::summary::FinishedFight;
use crate::log::{Log, LogError};

/// The finished fights of each log, one log at a time: give it `LogIndex::logs` for a whole folder. A log the game went on
/// with after a crash takes area and player from the one given before it, so give them oldest first.
pub fn fights_of<L: AsRef<Path>>(
    logs: impl IntoIterator<Item = L>,
    encounters: Encounters,
) -> impl Iterator<Item = (L, Result<Vec<FinishedFight>, LogError>)> {
    let encounters = encounters.with_scope(TimerScope::ForPhases);
    let mut resume = None;
    logs.into_iter().map(move |log| {
        let fights = fights_in(log.as_ref(), &encounters, &mut resume);
        (log, fights)
    })
}

/// `resume`: what the log before says, and then what this one does
fn fights_in(
    log: &Path,
    encounters: &Encounters,
    resume: &mut Option<AreaResume>,
) -> Result<Vec<FinishedFight>, LogError> {
    let mut engine = Engine::new().with_encounters(encounters.clone());
    engine.resume = resume.take();
    engine.run(Log::open(log)?.events()?, |_, _| {})?;
    *resume = match engine.last_line_at() {
        Some(_) => AreaResume::after(&engine, log),
        // The game leaves empty logs behind
        None => engine.resume.take(),
    };
    Ok(engine.fights().to_vec())
}
