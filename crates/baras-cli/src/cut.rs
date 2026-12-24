use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use baras_core::engine::TimerScope;
use baras_core::log::{Log, log_started_at};
use baras_core::output::{PullLines, cut_pull, log_file_name};
use baras_core::{EncounterSummary, Engine, HiddenNames};
use chrono::NaiveDateTime;
use clap::Args;

use crate::LogArgs;
use crate::definitions::Definitions;
use crate::error::CliError;

#[derive(Args)]
pub struct CutArgs {
    /// The combat log to cut from
    path: PathBuf,
    /// The pull's encounter_id in summary.json
    #[arg(long)]
    pull: u64,
    /// File to write, or an existing folder to write a log named by the game's own rule into
    #[arg(long, value_name = "PATH")]
    out: PathBuf,
    #[command(flatten)]
    log: LogArgs,
}

pub fn run(args: &CutArgs) -> Result<(), CliError> {
    let log = std::fs::read(&args.path).map_err(CliError::read(&args.path))?;
    let started_at = log_started_at(&args.path, args.log.date)?;
    let definitions = Definitions::load(&args.log)?;
    let mut source = Log::open(&args.path)?;
    if let Some(date) = args.log.date {
        source = source.on_date(date);
    }
    let mut engine = Engine::new().with_encounters(definitions.encounters()?.scope(TimerScope::ForPhases));
    engine.run(source.events()?, |_, _| {})?;

    let found = engine
        .fights()
        .iter()
        .find(|summary| summary.encounter_id == args.pull)
        .and_then(|summary| Some((summary, PullLines::of(summary)?)));
    let Some((summary, lines)) = found else {
        let known: Vec<_> = engine
            .fights()
            .iter()
            .map(|fight| fight.encounter_id.to_string())
            .collect();
        return Err(CliError::NoPull {
            path: args.path.clone(),
            pull: args.pull,
            known: known.join(", "),
        });
    };

    let mut cut = cut_pull(&log, &lines).concat();
    if let Some(hide) = args.log.hide_names() {
        // Numbered over the whole log, so a player has the same number here as in `parse`
        cut = HiddenNames::scan(&log, hide).rewrite(&cut);
    }
    let out = match args.out.is_dir() {
        true => args.out.join(log_file_name(pull_start(summary).unwrap_or(started_at))),
        false => args.out.clone(),
    };
    write_new(&out, &cut).map_err(CliError::write(&out))
}

fn pull_start(summary: &EncounterSummary) -> Option<NaiveDateTime> {
    summary.start_time.as_deref()?.parse().ok()
}

/// Never over an existing file: the folder can be the one the game logs to
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    File::create_new(path)?.write_all(bytes)
}
