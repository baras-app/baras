//! EV Pylons is won only when the loot vault spawns (`npc_appears` victory trigger).
//! Replays real log excerpts through the processor with the bundled definition.

use std::path::Path;

use crate::combat_log::LogParser;
use crate::dsl::{LoadedBoss, load_bosses_from_file};
use crate::state::SessionCache;

use super::{EventProcessor, GameSignal};

/// (start time, success) of every Pylons encounter that ended in the fixture
fn pylons_outcomes(fixture: &str) -> Vec<(String, bool)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let defs = load_bosses_from_file(&root.join("../definitions/encounters/operations/eternity_vault.toml")).unwrap();
    let bytes = std::fs::read(root.join("../test-log-files/fixtures").join(fixture)).unwrap();
    let content = String::from_utf8_lossy(&bytes);

    let parser = LogParser::new(chrono::Local::now().naive_local());
    let mut processor = EventProcessor::new();
    let mut cache = SessionCache::default();
    cache.load_boss_definitions(defs.into_iter().map(LoadedBoss::new).collect(), false);

    let mut outcomes = Vec::new();
    for (n, line) in content.lines().enumerate() {
        let Some(event) = parser.parse_line(n as u64, line) else {
            continue;
        };
        let (signals, _, _) = processor.process_event(event, &mut cache);
        for signal in &signals {
            let GameSignal::CombatEnded {
                encounter_id, success, ..
            } = signal
            else {
                continue;
            };
            let enc = cache.encounters().find(|e| e.id == *encounter_id).unwrap();
            if enc.active_boss_definition().is_some_and(|b| b.id == "pylons") {
                let start = enc.lifecycle.enter_combat_time.unwrap().time().to_string();
                outcomes.push((start, *success));
            }
        }
    }
    outcomes
}

/// Pylon Controls clicked during trash that then dropped combat: no vault, so a
/// wipe. The real attempt that follows (vault spawns while in combat) is a kill.
#[test]
fn pylons_without_vault_is_a_wipe_and_vault_is_a_kill() {
    assert_eq!(
        pylons_outcomes("ev_pylons_false_start_then_kill.txt"),
        vec![("11:18:31.447".to_string(), false), ("11:20:13.360".to_string(), true)]
    );
}

/// The last adds die (ExitCombat), the raid is teleported to the door and enters
/// combat with the vault, and the final ExitCombat lands ~20ms *before* the vault's
/// Death line. Seeing the vault (its TargetSets) is what makes it a kill.
#[test]
fn pylons_vault_fight_after_exit_is_a_kill() {
    assert_eq!(
        pylons_outcomes("ev_pylons_vault_after_exit.txt"),
        vec![("21:51:26.951".to_string(), true)]
    );
}
