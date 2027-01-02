mod anonymize;
mod check;
mod cut;
mod definitions;
mod effects;
mod error;
mod fights;
mod live;
mod logs;
mod output;
mod parse;
mod stderr;
mod timers;

use std::io::{self, Write};
use std::process::ExitCode;
use std::sync::LazyLock;

use baras_engine::check::{effect_schema, encounter_schema};
use baras_engine::log::HideNames;
use baras_engine::{RULES_VERSION, SCHEMA_VERSION};
use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::prelude::*;

use error::CliError;

static VERSION: LazyLock<String> = LazyLock::new(|| {
    let engine = baras_engine::VERSION;
    format!("{engine} (schema {SCHEMA_VERSION}, rules {RULES_VERSION})")
});

/// Reads Star Wars: The Old Republic combat logs with the BARAS engine.
#[derive(Parser)]
#[command(name = "baras-cli", version = VERSION.as_str())]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// What goes to standard error: lines to read, or one JSON object per line
    #[arg(long, value_enum, default_value_t = ErrorsAs::Text, global = true, value_name = "AS")]
    errors: ErrorsAs,
    /// Say more: -v fights and files, -vv every decision. RUST_LOG goes before it
    #[arg(short, long, action = ArgAction::Count, global = true)]
    verbose: u8,
    /// Only errors
    #[arg(short, long, global = true, conflicts_with = "verbose")]
    quiet: bool,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum ErrorsAs {
    Text,
    Json,
}

#[derive(Subcommand)]
enum Command {
    /// Turn a log, or a folder of logs, into Parquet and JSON (see docs/format.md)
    Parse(parse::ParseArgs),
    /// List the fights of a log: when, how long, how they ended
    Fights(fights::FightsArgs),
    /// Print every boss timer of one fight as JSON: when each bar ran, its alerts, phases and counters
    Timers(fights::FightArgs),
    /// Print every tracked effect of one fight as JSON: who had what, from when to when
    Effects(effects::EffectsArgs),
    /// Write one fight of a log as a log of its own
    Cut(cut::CutArgs),
    /// Copy a log, or a folder of logs, with Player 1, Player 2, … for the names and ids of players
    Anonymize(anonymize::AnonymizeArgs),
    /// Print what is in a folder of logs: who played, when and where
    Logs {
        /// Where the game writes its logs, or a copy of it: only names as the game gives them are listed
        folder: std::path::PathBuf,
        /// Replace the names and ids of who logged with Player 1, Player 2, …
        #[arg(long)]
        hide_names: bool,
    },
    /// Look for mistakes in definition files
    Check(check::CheckArgs),
    /// Print the JSON Schema of a definition file
    Schema { kind: SchemaKind },
    /// Follow the log the game is writing, one JSON message per line
    Live(live::LiveArgs),
}

#[derive(Clone, Copy, ValueEnum)]
enum SchemaKind {
    Encounter,
    Effect,
}

#[derive(Args, Clone)]
struct LogArgs {
    /// Definitions to parse with [default: the definitions folder beside this program]
    #[arg(long, value_name = "FOLDER", env = "BARAS_DEFINITIONS", hide_env = true)]
    definitions: Option<std::path::PathBuf>,
    /// Your own definitions, merged over the others
    #[arg(long, value_name = "FOLDER")]
    user_definitions: Option<std::path::PathBuf>,
    /// The day a renamed log was started, e.g. 2026-01-26 or 2026-01-26T20:15:00
    #[arg(long)]
    date: Option<baras_engine::log::LogDate>,
    /// Replace player names and ids with Player 1, Player 2, …
    #[arg(long, value_name = "WHO")]
    names: Option<NamesArg>,
}

#[derive(Args)]
struct PlayerArgs {
    /// Your alacrity in percent, without buffs: it shortens the effects it applies to
    #[arg(long, value_name = "PERCENT", default_value_t = 0.0, allow_negative_numbers = true, value_parser = percent)]
    alacrity: f32,
}

fn percent(text: &str) -> Result<f32, &'static str> {
    match text.parse::<f32>() {
        Ok(percent) if (0.0..=100.0).contains(&percent) => Ok(percent),
        _ => Err("not a number from 0 to 100, like 13.6"),
    }
}

impl PlayerArgs {
    fn settings(&self, definitions: &definitions::Definitions) -> Result<baras_engine::Settings, CliError> {
        Ok(baras_engine::Settings {
            alacrity_percent: self.alacrity,
            talents: definitions.talents()?,
            ..Default::default()
        })
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum NamesArg {
    /// Every player
    Hide,
    /// Every player but the one who logged
    HideOthers,
}

impl LogArgs {
    fn hide_names(&self) -> Option<HideNames> {
        self.names.map(|names| match names {
            NamesArg::Hide => HideNames::Everyone,
            NamesArg::HideOthers => HideNames::Others,
        })
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if cli.errors == ErrorsAs::Json {
        stderr::write_json();
    }
    if cli.quiet {
        stderr::be_quiet();
    }
    let level = match (cli.quiet, cli.verbose) {
        (true, _) => "error",
        (false, 0) => "warn",
        (false, 1) => "info",
        (false, _) => "debug",
    };
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level)))
        .with(stderr::EngineLines)
        .init();
    match run(cli.command) {
        Ok(()) => ExitCode::SUCCESS,
        // Whoever read standard output is gone
        Err(CliError::Messages(e)) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            stderr::error(&e);
            if e.is_usage() {
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}

fn run(command: Command) -> Result<(), CliError> {
    match command {
        Command::Parse(args) => parse::run(&args),
        Command::Fights(args) => fights::run(&args),
        Command::Timers(args) => timers::run(&args),
        Command::Effects(args) => effects::run(&args),
        Command::Cut(args) => cut::run(&args),
        Command::Anonymize(args) => anonymize::run(&args),
        Command::Logs { folder, hide_names } => logs::run(&folder, hide_names),
        Command::Check(args) => check::run(&args),
        Command::Schema { kind } => {
            let schema = match kind {
                SchemaKind::Encounter => encounter_schema(),
                SchemaKind::Effect => effect_schema(),
            };
            writeln!(io::stdout(), "{schema:#}").map_err(CliError::Messages)
        }
        Command::Live(args) => live::run(args),
    }
}
