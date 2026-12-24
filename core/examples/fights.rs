//! Prints the fights of a combat log, with what happened in them.
//!
//!     cargo run -p baras-core --example fights --features bundled -- combat_2026-12-18_20_00_00_123456.txt

use std::error::Error;

use baras_core::log::Log;
use baras_core::output::{FightReport, Signal, SignalConverter};
use baras_core::{Encounters, Engine};

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).ok_or("usage: fights <combat log>")?;
    // A renamed log needs its date: Log::open(path)?.on_date("2026-12-18".parse()?)
    let log = Log::open(path)?;

    let mut engine = Engine::new().with_encounters(Encounters::bundled());
    let mut converter = SignalConverter::default();
    engine.run(log.events()?, |engine, step| {
        for message in step.signals.iter().filter_map(|signal| converter.convert(signal)) {
            if !matches!(message.signal, Signal::BossHpChanged { .. }) {
                println!("{}  {:?}", message.t.time(), message.signal);
            }
        }
        if let Some(fight) = step.closed.and_then(|pull| engine.finished_fight(pull.encounter_id)) {
            let report = FightReport::new(fight, None);
            println!(
                "== {}: {:?} after {} s, {} players\n",
                report.name,
                report.result,
                report.duration_ms / 1000,
                report.players.len()
            );
        }
    })?;
    println!("{} fights", engine.fights().len());
    Ok(())
}
