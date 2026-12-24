mod csv;

use std::collections::HashMap;
use std::io::{self, Read};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use baras_core::atomic_write::write_atomic;
use baras_core::dsl::{build_area_index, load_area_definitions};
use baras_core::engine::{AreaLoader, Encounters, Engine, TimerScope};
use baras_core::log::{Log, LogError};
use baras_core::output::{FightReport, LogArea, LogPlayer, LogReport, PullAttribution, SCHEMA_VERSION, SignalMessage};
use baras_core::storage::{FinishedPull, PullRecorder, StorageError, encounter_filename};
use clap::{Args, ValueEnum};
use rayon::prelude::*;

use crate::LogArgs;
use crate::definitions::Definitions;
use crate::error::CliError;

const STANDARD_INPUT: &str = "-";

#[derive(Args)]
pub struct ParseArgs {
    /// A combat log, a folder of them, or - to read one from standard input (with --date)
    path: PathBuf,
    /// Folder to write to. A folder of logs gets one subfolder per log
    #[arg(long, value_name = "FOLDER")]
    out: PathBuf,
    #[command(flatten)]
    log: LogArgs,
    /// What to write
    #[arg(long, value_enum, value_delimiter = ',', default_values = ["events", "fights"])]
    with: Vec<Part>,
    /// How to write events and fights. summary.json comes with both
    #[arg(long, value_enum, default_value = "parquet")]
    format: Format,
    /// Threads to parse with [default: one per core]
    #[arg(long)]
    threads: Option<NonZeroUsize>,
    /// Refuse logs larger than this
    #[arg(long)]
    max_bytes: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Part {
    /// One file per pull
    Events,
    /// summary.json
    Fights,
    /// signals.ndjson
    Signals,
    /// Not available yet
    Analysis,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    Parquet,
    /// For spreadsheets. Fights also become fights.csv and players.csv
    Csv,
}

struct Job<'a> {
    args: &'a ParseArgs,
    definitions: &'a Definitions,
    areas: Arc<AreaLoader>,
    /// Write each pull on another thread while the engine goes on. A folder has its threads busy with other logs
    spread: bool,
}

pub fn run(args: &ParseArgs) -> Result<(), CliError> {
    if args.with.contains(&Part::Analysis) {
        return Err(CliError::NotAvailable("--with analysis"));
    }
    let is_folder = args.path != Path::new(STANDARD_INPUT)
        && std::fs::metadata(&args.path)
            .map_err(CliError::read(&args.path))?
            .is_dir();
    if is_folder && args.log.date.is_some() {
        return Err(CliError::DateWithFolder);
    }
    let logs = match is_folder {
        true => logs_in(&args.path).map_err(CliError::read(&args.path))?,
        false => vec![args.path.clone()],
    };
    if logs.is_empty() {
        return Err(CliError::NoLogs(args.path.clone()));
    }

    let definitions = Definitions::load(&args.log)?;
    let threads = args
        .threads
        .or_else(|| std::thread::available_parallelism().ok())
        .map_or(1, NonZeroUsize::get);
    let job = Job {
        args,
        definitions: &definitions,
        areas: area_loader(&definitions)?,
        spread: !is_folder && threads > 1,
    };
    // A single log has the engine on this thread
    let helpers = if is_folder { threads } else { threads.max(2) - 1 };
    if let Err(e) = rayon::ThreadPoolBuilder::new().num_threads(helpers).build_global() {
        eprintln!("--threads not used: {e}");
    }
    if !is_folder {
        return job.parse(&args.path, &args.out);
    }

    let failed = logs
        .par_iter()
        .filter(|log| {
            let out = args.out.join(log.file_stem().unwrap_or_default());
            job.parse(log, &out)
                .inspect_err(|e| eprintln!("skipped {}: {e}", log.display()))
                .is_err()
        })
        .count();
    match failed {
        0 => Ok(()),
        _ => Err(CliError::LogsFailed {
            failed,
            total: logs.len(),
        }),
    }
}

/// Without the empty ones the game leaves behind
fn logs_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut logs = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
            && std::fs::metadata(&path).is_ok_and(|file| file.is_file() && file.len() > 0)
        {
            logs.push(path);
        }
    }
    logs.sort();
    Ok(logs)
}

/// Finds which file has which area once, for every log
fn area_loader(definitions: &Definitions) -> Result<Arc<AreaLoader>, CliError> {
    let areas_in = |folder: &Path| {
        build_area_index(folder)
            .map_err(io::Error::other)
            .map_err(CliError::read(folder))
    };
    let mut index = areas_in(&definitions.folder)?;
    let user_folder = definitions.user_folder.clone();
    if let Some(folder) = &user_folder {
        index.extend(areas_in(folder)?);
    }
    Ok(Arc::new(move |area_id: i64| {
        load_area_definitions(&index, area_id, user_folder.as_deref(), false)
    }))
}

impl Job<'_> {
    fn wants(&self, part: Part) -> bool {
        self.args.with.contains(&part)
    }

    fn open(&self, path: &Path) -> Result<Log, CliError> {
        let mut log = if path == Path::new(STANDARD_INPUT) {
            standard_input(self.args.max_bytes)?
        } else {
            let size = std::fs::metadata(path).map_err(CliError::read(path))?.len();
            if let Some(max) = self.args.max_bytes
                && size > max
            {
                return Err(CliError::TooLarge {
                    path: path.to_path_buf(),
                    size,
                    max,
                });
            }
            Log::open(path)?
        };
        if let Some(date) = self.args.log.date {
            log = log.on_date(date);
        }
        if let Some(hide) = self.args.log.hide_names() {
            log = log.hide_names(hide);
        }
        Ok(log)
    }

    fn parse(&self, path: &Path, out: &Path) -> Result<(), CliError> {
        let mut events = self.open(path)?.events()?;
        std::fs::create_dir_all(out).map_err(CliError::write(out))?;

        let format = self.args.format;
        let failed: Mutex<Option<CliError>> = Mutex::new(None);
        let save = &|pull: FinishedPull| {
            if let Err(e) = format.write_events(&pull, out) {
                failed.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert(e);
            }
        };

        let encounters = Encounters::loader(Arc::clone(&self.areas)).scope(TimerScope::ForPhases);
        let mut engine = Engine::new().with_encounters(encounters);
        let mut recorder = self.wants(Part::Events).then(|| PullRecorder::new(0, usize::MAX));
        let mut events_files = HashMap::new();
        let mut signals = self.wants(Part::Signals).then(PullAttribution::default);
        let mut messages = Vec::new();
        let mut is_log = false;
        rayon::in_place_scope(|scope| {
            engine.run(&mut events, |engine, step| {
                is_log |= step.event.is_some();
                if let Some(signals) = &mut signals {
                    let is_boss_fight = |id| engine.finished_fight(id).is_some_and(|fight| fight.boss_id.is_some());
                    messages.extend(signals.push(&step.signals, is_boss_fight));
                }
                if let Some(recorder) = &mut recorder
                    && let Some(pull) = recorder.record(engine, step)
                    && let Some(closed) = step.closed
                    && engine.finished_fight(closed.encounter_id).is_some()
                {
                    events_files.insert(closed.encounter_id, format.events_file(pull.file));
                    match self.spread {
                        true => scope.spawn(move |_| save(pull)),
                        false => save(pull),
                    }
                }
            })
        })?;
        if let Some(e) = failed.into_inner().unwrap_or_else(|p| p.into_inner()) {
            return Err(e);
        }
        if !is_log {
            return Err(LogError::NotALog(path.to_path_buf()).into());
        }

        if let Some(mut signals) = signals {
            messages.extend(signals.finish());
            write_file(&out.join("signals.ndjson"), ndjson(&messages))?;
        }
        if self.wants(Part::Fights) {
            let report = self.report(&engine, events.dropped(), &events_files);
            if format == Format::Csv {
                write_file(&out.join("fights.csv"), csv::fights(&report.fights, &events_files))?;
                write_file(&out.join("players.csv"), csv::players(&report.fights))?;
            }
            let json = serde_json::to_vec_pretty(&report).map_err(io::Error::from);
            write_file(&out.join("summary.json"), json)?;
        }
        Ok(())
    }

    fn report(&self, engine: &Engine, unparsed_lines: u64, events_files: &HashMap<u64, String>) -> LogReport {
        let parquet_file = |id| match self.args.format {
            Format::Parquet => events_files.get(&id).cloned(),
            Format::Csv => None,
        };
        LogReport {
            schema_version: SCHEMA_VERSION,
            engine_version: env!("CARGO_PKG_VERSION").to_string(),
            definitions_hash: self.definitions.hash.clone(),
            player: LogPlayer::new(&engine.cache().player),
            area: LogArea::new(&engine.cache().current_area),
            unparsed_lines,
            fights: engine
                .fights()
                .iter()
                .map(|fight| FightReport::new(fight, parquet_file(fight.encounter_id)))
                .collect(),
        }
    }
}

impl Format {
    fn events_file(self, number: u32) -> String {
        match self {
            Self::Parquet => encounter_filename(number),
            Self::Csv => format!("{number:04}.csv"),
        }
    }

    fn write_events(self, pull: &FinishedPull, out: &Path) -> Result<(), CliError> {
        if self == Self::Csv {
            let path = out.join(self.events_file(pull.file));
            return csv::write_events(pull, &path).map_err(CliError::write(&path));
        }
        pull.write(out).map_err(|e| match e {
            StorageError::Create { path, source } => CliError::Write { path, source },
            StorageError::Write { path, source } => CliError::Write {
                path,
                source: io::Error::other(source),
            },
        })
    }
}

/// Held whole only when its size has to be known first
fn standard_input(max_bytes: Option<u64>) -> Result<Log, CliError> {
    let Some(max) = max_bytes else {
        return Ok(Log::from_reader(io::stdin()));
    };
    let mut bytes = Vec::new();
    io::stdin()
        .take(max.saturating_add(1))
        .read_to_end(&mut bytes)
        .and_then(|size| match size as u64 > max {
            true => Err(io::Error::other(format!("more than the --max-bytes of {max}"))),
            false => Ok(()),
        })
        .map_err(CliError::read(Path::new("standard input")))?;
    Ok(Log::from_bytes(bytes))
}

fn ndjson(signals: &[SignalMessage]) -> io::Result<Vec<u8>> {
    let mut lines = Vec::new();
    for signal in signals {
        serde_json::to_writer(&mut lines, signal)?;
        lines.push(b'\n');
    }
    Ok(lines)
}

fn write_file(path: &Path, contents: io::Result<Vec<u8>>) -> Result<(), CliError> {
    contents
        .and_then(|bytes| write_atomic(path, &bytes))
        .map_err(CliError::write(path))
}
