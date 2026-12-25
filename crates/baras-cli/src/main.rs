mod check;
mod cut;
mod definitions;
mod error;
mod live;
mod logs;
mod output;
mod parse;

use std::io::IsTerminal;
use std::process::ExitCode;
use std::sync::LazyLock;

use baras_engine::check::{effect_schema, encounter_schema};
use baras_engine::log::HideNames;
use baras_engine::{RULES_VERSION, SCHEMA_VERSION};
use clap::{Args, Parser, Subcommand, ValueEnum};
use tracing_subscriber::EnvFilter;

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
}

#[derive(Subcommand)]
enum Command {
    /// Turn a log, or a folder of logs, into Parquet and JSON (see docs/format.md)
    Parse(parse::ParseArgs),
    /// Write one pull of a log as a log of its own
    Cut(cut::CutArgs),
    /// Print what is in a folder of logs: who played, when and where
    Logs { folder: std::path::PathBuf },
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

#[derive(Args)]
struct LogArgs {
    /// Definitions to parse with [default: the definitions folder beside this program]
    #[arg(long, value_name = "FOLDER")]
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
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")))
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .init();
    match run(Cli::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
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
        Command::Cut(args) => cut::run(&args),
        Command::Logs { folder } => logs::run(&folder),
        Command::Check(args) => check::run(&args),
        Command::Schema { kind } => {
            let schema = match kind {
                SchemaKind::Encounter => encounter_schema(),
                SchemaKind::Effect => effect_schema(),
            };
            println!("{schema:#}");
            Ok(())
        }
        Command::Live(args) => live::run(args),
    }
}
