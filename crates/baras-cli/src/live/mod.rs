mod feed;
mod followed_log;
pub mod messages;
mod port;
mod stream;

use baras_engine::shown;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use baras_engine::fight::summary::FinishedFight;
use baras_engine::log::default_folder;
use baras_engine::{Checkpoint, Live, Log};
use clap::{Args, ValueEnum};
use serde::Deserialize;

use crate::definitions::Definitions;
use crate::error::CliError;
use crate::stderr;
use crate::{LogArgs, PlayerArgs};

use feed::Feed;
use followed_log::{FollowedLog, Trouble};
use port::Port;
use stream::Stream;

/// As the app: bars and cues are never later than this
const UPDATE_EVERY: Duration = Duration::from_millis(30);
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
    #[arg(long, requires = "replay", allow_negative_numbers = true, value_parser = parse_speed)]
    speed: Option<f64>,
    /// What the parse worker of this version wrote about the newest log: goes on from there
    #[arg(long, value_name = "FILE", conflicts_with = "replay", hide = true)]
    resume: Option<PathBuf>,
    /// Also answer GET / on this port of this computer with the fight, timers and effects as they are now
    #[arg(long)]
    port: Option<u16>,
    /// Let web pages ask the port too. Then every website open in a browser on this computer can read it
    #[arg(long, requires = "port")]
    allow_browsers: bool,
    /// Also the timer sounds and countdowns that are turned off in the definitions
    #[arg(long)]
    all_sounds: bool,
    #[command(flatten)]
    log: LogArgs,
    #[command(flatten)]
    player: PlayerArgs,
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
    /// The fight going on and its players, and the result of each that ended. Bosses are only known with encounters
    Fights,
    /// Bosses, phases and boss timers
    Encounters,
    /// Buffs, debuffs and cooldowns
    Effects,
    /// What happens, as it happens
    Signals,
    /// Sounds, countdowns and alert texts of timers and effects: needs encounters or effects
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
    let is_replay = args.replay.is_some();
    let speed = args.speed.unwrap_or(1.0) as f32;
    let (date, names) = (args.log.date, args.log.hide_names());
    // Who logged, and so who is hidden, can come after the first mention of a player
    if !is_replay && (date.is_some() || names.is_some()) {
        return Err(CliError::OnlyReplay);
    }
    let (encounters, effects) = (
        args.with.contains(&Part::Encounters),
        args.with.contains(&Part::Effects),
    );
    if args.with.contains(&Part::Cues) && !encounters && !effects {
        return Err(CliError::CuesAlone);
    }
    if args.with.contains(&Part::Fights) && !encounters {
        stderr::note("boss fights will be listed as trash: add encounters to --with to tell them apart");
    }
    let mut log = FollowedLog {
        replayed: args.replay.clone(),
        date,
        names_hidden: names.is_some(),
        definitions_hash: None,
        trouble: Trouble::default(),
        introduced: None,
    };
    let mut port = args
        .port
        .map(|port| Port::open(port, args.allow_browsers))
        .transpose()?;
    if let Some(address) = port.as_ref().and_then(Port::address) {
        stderr::note(format_args!("the state is at http://{address}/"));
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
            let logs = args.log_dir.or_else(default_folder).ok_or(CliError::NoGameFolder)?;
            Live::follow(folder.insert(logs).clone())
        }
    };
    if let Some(path) = args.resume {
        let text = std::fs::read(&path).map_err(CliError::read(&path))?;
        let parsed: WorkerOutput =
            serde_json::from_slice(&text).map_err(|source| CliError::NotFromWorker { path, source })?;
        // Without one no fight has ended yet
        if let Some(checkpoint) = parsed.checkpoint {
            live = live.resume_from(checkpoint, parsed.encounters);
        }
    }
    if encounters || effects {
        let definitions = Definitions::load(&args.log)?;
        if encounters {
            let mut encounters = definitions.encounters()?;
            if args.all_sounds {
                encounters = encounters.with_all_sounds();
            }
            log.definitions_hash = encounters.hash();
            live = live.with_encounters(encounters);
        }
        if effects {
            live = live
                .with_effects(definitions.effects()?)
                .with_settings(args.player.settings(&definitions)?);
        }
    }

    let mut live = live.start()?;
    let mut feed = Feed::new(&args.with, speed);
    let mut stream = Stream::new();
    let mut messages = Vec::new();
    let mut log_number = live.log_number();
    if let Some(folder) = folder.filter(|_| live.log().is_none()) {
        stderr::note(format_args!(
            "no log yet in {}, waiting for one. The game writes it with combat logging turned on",
            shown(&folder)
        ));
    }
    log.introduce(&live, &mut messages);
    let mut was_catching_up = live.is_catching_up();
    if !was_catching_up {
        feed.where_it_stands(live.engine(), &mut messages);
        feed.changes(live.engine(), Instant::now(), &mut messages);
    }
    stream.send(&mut messages)?;
    while !live.is_over() {
        if !live.is_catching_up() {
            std::thread::sleep(UPDATE_EVERY);
        }
        if let Some(port) = &mut port {
            port.answer(|| feed.state(live.engine(), log.introduced.clone(), live.is_catching_up()));
        }
        let steps = match live.update() {
            Ok(steps) => steps,
            Err(e) if is_replay => return Err(e.into()),
            Err(e) => {
                // A virus scanner or a sync program can hold the file for a moment
                log.trouble.unreadable(&e, &mut messages);
                stream.send(&mut messages)?;
                std::thread::sleep(RETRY_AFTER);
                continue;
            }
        };
        if !steps.is_empty() {
            log.trouble.readable();
        }
        if live.log_number() != log_number {
            log_number = live.log_number();
            feed = Feed::new(&args.with, speed);
            log.introduce(&live, &mut messages);
        }
        // Lines from before the log was opened are not news
        if live.is_catching_up() {
            was_catching_up = true;
            stream.send(&mut messages)?;
            continue;
        }
        log.trouble.look(&live, Instant::now(), &mut messages);
        if std::mem::take(&mut was_catching_up) {
            feed.where_it_stands(live.engine(), &mut messages);
        }
        feed.steps(live.engine(), &steps, &mut messages);
        feed.cues(live.take_cues(), &mut messages);
        feed.changes(live.engine(), Instant::now(), &mut messages);
        stream.send(&mut messages)?;
    }
    Ok(())
}
