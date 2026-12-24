//! What is wrong with definition files, including everything that loads without an error and then does nothing

mod boss;
mod effects;
mod encounters;
mod fields;
mod files;
mod finding;
mod numbers;
mod overlay;
mod place;
mod problem;
mod reference;
#[cfg(feature = "schema")]
mod schema;
mod shape;
mod source;
mod suggest;
mod trigger;

use std::io;
use std::path::Path;

pub(crate) use boss::validate_boss;
pub(crate) use files::toml_files;
pub(crate) use numbers::{refuse_bad_bosses, refuse_bad_effects};
pub use problem::{Level, Problem};
#[cfg(feature = "schema")]
pub use schema::{effect_schema, encounter_schema};

use files::Files;

#[derive(Debug, Clone, Default)]
pub struct CheckReport {
    pub problems: Vec<Problem>,
    /// What an overlay changes, and what could not be checked
    pub notes: Vec<String>,
}

/// Checks a definition file or every one in a folder. `bundled` is the definitions folder BARAS ships, which overlays
/// are merged into. Writes nothing.
pub fn check_path(path: &Path, bundled: Option<&Path>) -> io::Result<CheckReport> {
    let mut files = Files::new(path, bundled)?;
    files.check()?;
    Ok(files.report)
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
