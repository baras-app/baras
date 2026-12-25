use std::path::{Path, PathBuf};

use baras_engine::check::check_path;
use baras_engine::dsl::Level;
use clap::Args;

use crate::definitions;
use crate::error::CliError;
use crate::stderr;

#[derive(Args)]
pub struct CheckArgs {
    /// A definition file, or a folder of them
    path: PathBuf,
    /// Definitions these are merged over [default: the definitions folder beside this program, if there is one]
    #[arg(long, value_name = "FOLDER", env = "BARAS_DEFINITIONS", hide_env = true)]
    definitions: Option<PathBuf>,
}

pub fn run(args: &CheckArgs) -> Result<(), CliError> {
    let bundled = match &args.definitions {
        Some(folder) => Some(definitions::existing(folder)?),
        None => definitions::beside_program().filter(|folder| folder.is_dir()),
    };
    report(&args.path, bundled.as_deref())
}

/// Prints every problem and note. Err when one of them is an error.
pub fn report(path: &Path, bundled: Option<&Path>) -> Result<(), CliError> {
    let report = check_path(path, bundled).map_err(CliError::read(path))?;
    report.problems.iter().for_each(stderr::problem);
    report.notes.iter().for_each(stderr::note);
    let errors = report
        .problems
        .iter()
        .filter(|problem| matches!(problem.level, Level::Error))
        .count();
    match errors {
        0 => Ok(()),
        _ => Err(CliError::BadDefinitions(errors)),
    }
}

/// Before a log is read: only what makes the numbers wrong
pub fn refuse_errors(path: &Path, bundled: Option<&Path>) -> Result<(), CliError> {
    let report = check_path(path, bundled).map_err(CliError::read(path))?;
    let errors: Vec<_> = report
        .problems
        .iter()
        .filter(|problem| matches!(problem.level, Level::Error))
        .collect();
    errors.iter().copied().for_each(stderr::problem);
    match errors.len() {
        0 => Ok(()),
        count => Err(CliError::BadDefinitions(count)),
    }
}
