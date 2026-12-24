mod feed;
mod messages;

use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use baras_core::context::{AppConfig, AppConfigExt};
use baras_core::log::Log;
use baras_core::output::LiveMessage;
use baras_core::state::ParseWorkerOutput;
use baras_core::{Game, Live};
use clap::{Args, ValueEnum};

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
        None => Live::follow(
            args.log_dir
                .unwrap_or_else(|| AppConfig::load_with_defaults().log_directory.into()),
        ),
    };
    if let Some(path) = args.resume {
        let text = std::fs::read(&path).map_err(CliError::read(&path))?;
        let parsed: ParseWorkerOutput =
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

    let mut game = live.start()?;
    let mut feed = Feed::new(&args.with);
    let mut out = BufWriter::new(io::stdout().lock());
    let mut messages = Vec::new();
    let mut log_number = game.log_number();
    let mut last_error = None;
    if !is_replay {
        say_which_log(&game);
    }
    feed.where_it_stands(&game, &mut messages);
    feed.changes(&game, Instant::now(), &mut messages);
    write(&mut out, &mut messages).map_err(CliError::Messages)?;
    while !game.is_over() {
        std::thread::sleep(UPDATE_EVERY);
        let steps = match game.update() {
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
        if game.log_number() != log_number {
            log_number = game.log_number();
            feed = Feed::new(&args.with);
            say_which_log(&game);
        }
        feed.signals(&steps, &mut messages);
        feed.cues(game.take_cues(), &mut messages);
        feed.changes(&game, Instant::now(), &mut messages);
        write(&mut out, &mut messages).map_err(CliError::Messages)?;
    }
    Ok(())
}

fn say_which_log(game: &Game) {
    if let Some(log) = game.log() {
        eprintln!("following {}", log.display());
    } else {
        eprintln!("no log yet");
    }
}

fn write(out: &mut impl Write, messages: &mut Vec<LiveMessage>) -> io::Result<()> {
    for message in messages.drain(..) {
        serde_json::to_writer(&mut *out, &message)?;
        out.write_all(b"\n")?;
    }
    out.flush()
}
