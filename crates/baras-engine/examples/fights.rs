//! Prints the fights of a combat log, with what happened in them.
//!
//!     cargo run -p baras-engine --example fights --features bundled -- combat_2026-12-18_20_00_00_123456.txt

use std::error::Error;

use baras_engine::{Encounters, Engine, GameSignal, Log};

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).ok_or("usage: fights <combat log>")?;
    // A renamed log needs its date: Log::open(path)?.on_date("2026-12-18".parse()?)
    let log = Log::open(path)?;

    let mut engine = Engine::new().with_encounters(Encounters::bundled());
    engine.run(log.events()?, |engine, step| {
        for signal in &step.signals {
            let time = signal.timestamp().time();
            match signal {
                GameSignal::BossEncounterDetected { boss_name, .. } => println!("{time}  {boss_name}"),
                GameSignal::PhaseChanged { new_phase, .. } => println!("{time}  phase {new_phase}"),
                GameSignal::EntityDeath { entity_name, .. } => println!("{time}  {entity_name} died"),
                _ => {}
            }
        }
        if let Some(fight) = step.closed.and_then(|pull| engine.finished_fight(pull.encounter_id)) {
            println!(
                "== {}: {} after {} s, {} players\n",
                fight.name,
                if fight.success { "won" } else { "lost" },
                fight.duration_seconds,
                fight.players.len()
            );
        }
    })?;
    println!("{} fights", engine.fights().len());
    Ok(())
}
