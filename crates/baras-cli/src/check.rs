use std::path::{Path, PathBuf};

use baras_engine::check::check_path;
use baras_engine::dsl::{Level, Problem};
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

/// Prints every problem and note. Err when one of them is an error.
pub fn run(args: &CheckArgs) -> Result<(), CliError> {
    let bundled = match &args.definitions {
        Some(folder) => Some(definitions::existing(folder)?),
        None => definitions::beside_program().filter(|folder| folder.is_dir()),
    };
    let path = &args.path;
    let report = check_path(path, bundled.as_deref()).map_err(CliError::read(path))?;
    if path.is_dir() && !definitions::has_files(path) {
        return Err(CliError::NothingToCheck(path.clone()));
    }
    report.problems.iter().for_each(stderr::problem);
    report.notes.iter().for_each(stderr::note);
    let errors = report.problems.iter().filter(|problem| is_error(problem)).count();
    if errors > 0 && bundled.is_none() {
        stderr::note("checked alone. If these change other definitions, pass the folder of those with --definitions");
    }
    refuse(errors)
}

/// For the definitions that come with BARAS: with a mistake in them the numbers would be wrong without saying so
pub fn refuse_errors(folder: &Path) -> Result<(), CliError> {
    let errors = errors_in(folder, None)?;
    errors.iter().for_each(stderr::problem);
    refuse(errors.len())
}

fn refuse(errors: usize) -> Result<(), CliError> {
    match errors {
        0 => Ok(()),
        _ => Err(CliError::BadDefinitions(errors)),
    }
}

pub fn errors_in(path: &Path, bundled: Option<&Path>) -> Result<Vec<Problem>, CliError> {
    let report = check_path(path, bundled).map_err(CliError::read(path))?;
    Ok(report.problems.into_iter().filter(is_error).collect())
}

fn is_error(problem: &Problem) -> bool {
    problem.level == Level::Error
}

/// A mistake the program goes on with, and what the loader did about it where the message does not say
pub fn as_warning(mut mistake: Problem) -> Problem {
    let outcome = match mistake.code {
        "syntax" | "newer-version" | "unreadable" => Some("Nothing in this file is used"),
        "invalid" if mistake.item == "file" && !mistake.message.contains("skipped") => {
            Some("Nothing in this file is used")
        }
        "unknown-reference" | "never-true" | "never-fires" | "empty-list" | "missing-field" => {
            Some("It is used as it is written")
        }
        _ => None,
    };
    if let Some(outcome) = outcome {
        mistake.message = format!("{}. {outcome}", mistake.message);
    }
    mistake.level = Level::Warning;
    mistake
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mistake_becomes_a_warning_that_says_what_happened() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("mine.toml");
        std::fs::write(&path, "[area]\narea_id = = 5\n").unwrap();
        let errors = errors_in(&path, None).unwrap();
        assert_eq!(errors.len(), 1);
        let warning = as_warning(errors[0].clone());
        assert_eq!(warning.level, Level::Warning);
        assert!(warning.message.ends_with("Nothing in this file is used"));
    }
}
