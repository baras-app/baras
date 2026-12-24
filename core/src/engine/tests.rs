use chrono::NaiveDateTime;

use super::{Engine, Opening, Status};
use crate::combat_log::{CombatEvent, LogParser};

fn events() -> Vec<CombatEvent> {
    let started = NaiveDateTime::parse_from_str("2026-12-18T20:00:00", "%Y-%m-%dT%H:%M:%S").unwrap();
    let parser = LogParser::new(started);
    let player = "@Tester#689000000000001|(1.00,2.00,3.00,4.00)|(1000/1000)";
    let target = "Training Dummy {111}:222000000001|(1.00,2.00,3.00,4.00)|(500/1000)";
    [
        format!("[20:00:00.000] [{player}] [] [] [Event {{836045448945472}}: EnterCombat {{836045448945489}}] ()"),
        format!(
            "[20:00:01.000] [{player}] [{target}] [Slash {{812105301229568}}] \
             [ApplyEffect {{836045448945477}}: Damage {{836045448945501}}] (100 energy {{836045448940874}}) <100>"
        ),
        format!("[20:00:10.000] [{player}] [] [] [Event {{836045448945472}}: ExitCombat {{836045448945490}}] ()"),
    ]
    .iter()
    .zip(1..)
    .map(|(line, number)| parser.parse_line(number, line).expect(line))
    .collect()
}

#[test]
fn without_definitions_it_still_finds_fights_and_finish_closes_one_in_its_grace_window() {
    let mut engine = Engine::new();
    let closed_early = events().into_iter().any(|event| engine.push(event).closed.is_some());
    assert!(!closed_early);
    assert!(engine.fight().is_some(), "combat may still go on");
    assert!(engine.fights().is_empty());

    let closed = engine.finish().closed.expect("the fight ends with the log");
    assert_eq!(closed.opening, Opening::NextLine);
    let fight = engine.finished_fight(closed.encounter_id).expect("its summary");
    assert_eq!(fight.duration_ms, 10_000);
    assert!(engine.fight().is_none());
    assert!(engine.finish().closed.is_none(), "only once");

    assert_eq!(engine.status(), Status::NoArea);
    assert!(engine.boss_timers().is_empty());
    assert_eq!(engine.effects().count(), 0);
    assert!(engine.take_cues().is_empty());
}
