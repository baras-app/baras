mod feed;
mod messages;

use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::output::LiveMessage;
use baras_engine::encounter::summary::FinishedFight;
use baras_engine::log::default_folder;
use baras_engine::{Checkpoint, Live, Log};
use clap::{Args, ValueEnum};
use serde::Deserialize;

use crate::LogArgs;
use crate::definitions::Definitions;
use crate::error::CliError;

use feed::Feed;

const UPDATE_EVERY: Duration = Duration::from_millis(50);
const RETRY_AFTER: Duration = Duration::from_secs(1);

#[derive(Args)]
pub struct LiveArgs {
    /// Folder the game writes its logs to [default: where the game keeps them]
    #[arg(long, value_name = "FOLDER", conflicts_with = "replay")]
    log_dir: Option<PathBuf>,
    /// Play an old log as if the game were writing it now, and stop at its end
    #[arg(long, value_name = "LOG")]
    replay: Option<PathBuf>,
    /// How much faster than the game to play it
    #[arg(long, requires = "replay", value_parser = parse_speed)]
    speed: Option<f64>,
    /// What the parse worker of this version wrote about the newest log: goes on from there
    #[arg(long, value_name = "FILE", conflicts_with = "replay", hide = true)]
    resume: Option<PathBuf>,
    #[command(flatten)]
    log: LogArgs,
    /// What to send
    #[arg(
        long,
        value_enum,
        value_delimiter = ',',
        default_values = ["fights", "encounters", "effects", "signals", "cues"]
    )]
    with: Vec<Part>,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Part {
    /// The fight going on and its players
    Fights,
    /// Bosses, phases and boss timers
    Encounters,
    /// Buffs, debuffs and cooldowns
    Effects,
    /// What happens, as it happens
    Signals,
    /// Sounds, countdowns and alert texts of timers and effects
    Cues,
}

/// The part of the parse worker's output that says where to go on
#[derive(Deserialize)]
struct WorkerOutput {
    checkpoint: Option<Checkpoint>,
    encounters: Vec<FinishedFight>,
}

fn parse_speed(text: &str) -> Result<f64, String> {
    match text.parse::<f64>() {
        Ok(speed) if speed.is_finite() && speed > 0.0 => Ok(speed),
        _ => Err("not a number above 0".to_string()),
    }
}

pub fn run(args: LiveArgs) -> Result<(), CliError> {
    match play(args) {
        // Whoever read the messages is gone
        Err(CliError::Messages(e)) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

fn play(args: LiveArgs) -> Result<(), CliError> {
    let is_replay = args.replay.is_some();
    let (date, names) = (args.log.date, args.log.hide_names());
    // Who logged, and so who is hidden, can come after the first mention of a player
    if !is_replay && (date.is_some() || names.is_some()) {
        return Err(CliError::OnlyReplay);
    }
    let mut folder = None;
    let mut live = match args.replay {
        Some(path) => {
            let mut log = Log::open(path)?;
            if let Some(date) = date {
                log = log.on_date(date);
            }
            if let Some(names) = names {
                log = log.hide_names(names);
            }
            Live::replay(log, args.speed.unwrap_or(1.0))
        }
        None => {
            let game_folder = || default_folder().unwrap_or_default();
            Live::follow(folder.insert(args.log_dir.unwrap_or_else(game_folder)).clone())
        }
    };
    if let Some(path) = args.resume {
        let text = std::fs::read(&path).map_err(CliError::read(&path))?;
        let parsed: WorkerOutput =
            serde_json::from_slice(&text).map_err(|source| CliError::NotFromWorker { path, source })?;
        // Without one no pull has ended yet
        if let Some(checkpoint) = parsed.checkpoint {
            live = live.resume_from(checkpoint, parsed.encounters);
        }
    }
    let (encounters, effects) = (
        args.with.contains(&Part::Encounters),
        args.with.contains(&Part::Effects),
    );
    if encounters || effects {
        let definitions = Definitions::load(&args.log)?;
        if encounters {
            live = live.with_encounters(definitions.encounters()?);
        }
        if effects {
            live = live.with_effects(definitions.effects()?);
        }
    }

    let mut live = live.start()?;
    let mut feed = Feed::new(&args.with);
    let mut out = BufWriter::new(io::stdout().lock());
    let mut messages = Vec::new();
    let mut log_number = live.log_number();
    let mut last_error = None;
    if let Some(folder) = &folder {
        say_which_log(&live, folder);
    }
    let mut was_catching_up = live.is_catching_up();
    if !was_catching_up {
        feed.where_it_stands(live.engine(), &mut messages);
        feed.changes(live.engine(), Instant::now(), &mut messages);
        write(&mut out, &mut messages).map_err(CliError::Messages)?;
    }
    while !live.is_over() {
        if !live.is_catching_up() {
            std::thread::sleep(UPDATE_EVERY);
        }
        let steps = match live.update() {
            Ok(steps) => steps,
            Err(e) if is_replay => return Err(e.into()),
            Err(e) => {
                // A virus scanner or a sync program can hold the file for a moment
                let error = e.to_string();
                if last_error.as_ref() != Some(&error) {
                    eprintln!("{error}, trying again");
                    last_error = Some(error);
                }
                std::thread::sleep(RETRY_AFTER);
                continue;
            }
        };
        last_error = None;
        if live.log_number() != log_number {
            log_number = live.log_number();
            feed = Feed::new(&args.with);
            if let Some(folder) = &folder {
                say_which_log(&live, folder);
            }
        }
        // Lines from before the log was opened are not news
        if live.is_catching_up() {
            was_catching_up = true;
            continue;
        }
        if std::mem::take(&mut was_catching_up) {
            feed.where_it_stands(live.engine(), &mut messages);
        }
        feed.signals(&steps, &mut messages);
        feed.cues(live.take_cues(), &mut messages);
        feed.changes(live.engine(), Instant::now(), &mut messages);
        write(&mut out, &mut messages).map_err(CliError::Messages)?;
    }
    Ok(())
}

fn say_which_log(live: &Live, folder: &Path) {
    if let Some(log) = live.log() {
        eprintln!("following {}", log.display());
    } else {
        eprintln!(
            "no log yet in {}, waiting for one. The game writes it with combat logging turned on",
            folder.display()
        );
    }
}

fn write(out: &mut impl Write, messages: &mut Vec<LiveMessage>) -> io::Result<()> {
    for message in messages.drain(..) {
        serde_json::to_writer(&mut *out, &message)?;
        out.write_all(b"\n")?;
    }
    out.flush()
}
