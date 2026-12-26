use std::io::{self, Write};
use std::path::{Path, PathBuf};

use baras_engine::fight::summary::FinishedFight;
use baras_engine::log::{LogError, log_started_at};
use baras_engine::{Engine, Log, TimerScope};
use clap::Args;

use crate::LogArgs;
use crate::definitions::Definitions;
use crate::error::CliError;
use crate::output::FightReport;

#[derive(Args)]
pub struct FightsArgs {
    /// The combat log
    path: PathBuf,
    #[command(flatten)]
    log: LogArgs,
}

/// One fight of a log
#[derive(Args)]
pub struct FightArgs {
    /// The combat log
    pub path: PathBuf,
    /// The fight's number, as `fights` lists it (fight_id in summary.json)
    #[arg(long, allow_negative_numbers = true, value_parser = fight_number)]
    pub fight: u64,
    #[command(flatten)]
    pub log: LogArgs,
}

pub fn fight_number(text: &str) -> Result<u64, &'static str> {
    text.parse().map_err(|_| "not a number that `baras-cli fights` lists")
}

pub fn open(path: &Path, args: &LogArgs) -> Result<Log, CliError> {
    let mut log = Log::open(path)?;
    if let Some(date) = args.date {
        log = log.on_date(date);
    }
    if let Some(names) = args.hide_names() {
        log = log.hide_names(names);
    }
    Ok(log)
}

/// The log read to its end, for its fights
pub fn read(path: &Path, args: &LogArgs, definitions: &Definitions) -> Result<Engine, CliError> {
    let log = open(path, args)?;
    // One without a date is refused before the definitions are read
    log_started_at(path, args.date)?;
    let mut engine = Engine::new().with_encounters(definitions.encounters()?.with_scope(TimerScope::ForPhases));
    let mut is_log = false;
    engine.run(log.events()?, |_, step| is_log |= step.event.is_some())?;
    match is_log {
        true => Ok(engine),
        false => Err(LogError::NotALog(path.to_path_buf()).into()),
    }
}

pub fn find<'a>(engine: &'a Engine, path: &Path, fight: u64) -> Result<&'a FinishedFight, CliError> {
    engine
        .finished_fight(fight)
        .ok_or_else(|| no_fight(engine, path, fight))
}

pub fn no_fight(engine: &Engine, path: &Path, fight: u64) -> CliError {
    let known: Vec<_> = engine.fights().iter().map(|fight| fight.fight_id.to_string()).collect();
    CliError::NoFight {
        path: path.to_path_buf(),
        fight,
        known: match known.is_empty() {
            true => "none".to_string(),
            false => known.join(", "),
        },
    }
}

pub fn print_json(value: &impl serde::Serialize) -> Result<(), CliError> {
    let json = serde_json::to_string_pretty(value)
        .map_err(io::Error::from)
        .map_err(CliError::Messages)?;
    writeln!(io::stdout(), "{json}").map_err(CliError::Messages)
}

const COLUMNS: usize = 8;

pub fn run(args: &FightsArgs) -> Result<(), CliError> {
    let engine = read(&args.path, &args.log, &Definitions::load(&args.log)?)?;
    let head = [
        "NUMBER",
        "START",
        "LENGTH",
        "RESULT",
        "PLAYERS",
        "DEATHS",
        "FIGHT",
        "DIFFICULTY",
    ];
    let mut rows = vec![head.map(String::from)];
    rows.extend(engine.fights().iter().map(|fight| row(&FightReport::new(fight, None))));

    let mut widths = [0; COLUMNS];
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let mut out = io::stdout().lock();
    for row in &rows {
        let mut line = String::new();
        for (cell, width) in row.iter().zip(widths) {
            line.push_str(cell);
            line.extend(std::iter::repeat_n(' ', width + 2 - cell.chars().count()));
        }
        writeln!(out, "{}", line.trim_end()).map_err(CliError::Messages)?;
    }
    Ok(())
}

fn row(fight: &FightReport) -> [String; COLUMNS] {
    let secs = fight.duration_ms / 1000;
    [
        fight.fight_id.to_string(),
        fight.start.clone().unwrap_or_default().replace('T', " "),
        format!("{}:{:02}", secs / 60, secs % 60),
        serde_json::to_value(fight.result)
            .ok()
            .and_then(|result| Some(result.as_str()?.replace('_', " ")))
            .unwrap_or_default(),
        fight.players.len().to_string(),
        fight.deaths.len().to_string(),
        fight.name.clone(),
        fight.difficulty.clone().unwrap_or_default(),
    ]
}
