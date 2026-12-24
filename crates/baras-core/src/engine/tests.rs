use chrono::{NaiveDateTime, TimeDelta};

use super::{Checkpoint, Encounters, Engine, GameTime, Opening, Status};
use crate::combat_log::{CombatEvent, LogParser};
use crate::log::Position;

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

#[test]
fn a_resumed_engine_finds_the_same_fights_as_one_that_read_the_whole_log() {
    // The second EnterCombat ends the first fight and starts the next
    let lines: Vec<CombatEvent> = (0..3)
        .flat_map(|fight| {
            events().into_iter().map(move |mut event| {
                event.timestamp += TimeDelta::minutes(fight);
                event.line_number += 3 * fight as u64;
                event
            })
        })
        .collect();
    let mut whole = Engine::new();
    let mut checkpoints = Vec::new();
    for line in &lines {
        if let Some(closed) = whole.push(line.clone()).closed {
            assert_eq!(closed.opening, Opening::ThisLine { starts_combat: true });
            let position = Position {
                byte: 0,
                line: line.line_number,
            };
            let checkpoint = whole.checkpoint(closed.opening, position, None);
            checkpoints.push((serde_json::to_string(&checkpoint).unwrap(), whole.fights().to_vec()));
        }
    }
    whole.finish();
    assert_eq!(checkpoints.len(), 2);

    for (nth, (saved, fights)) in (1..).zip(checkpoints) {
        let checkpoint: Checkpoint = serde_json::from_str(&saved).unwrap();
        assert_eq!(checkpoint.pulls(), nth);
        let from = checkpoint.position.line;
        let mut resumed = Engine::new();
        resumed.resume(checkpoint, fights);
        for line in lines.iter().filter(|line| line.line_number >= from) {
            resumed.push(line.clone());
        }
        resumed.finish();
        assert_eq!(
            serde_json::to_value(resumed.fights()).unwrap(),
            serde_json::to_value(whole.fights()).unwrap()
        );
    }
}

const CHAIN: &str = r#"
[area]
name = "Dxun"
area_id = 833571547775792

[[boss]]
id = "b"
name = "B"

[[boss.entities]]
name = "B"
ids = [111]
is_boss = true

[[boss.phase]]
id = "p1"
name = "P1"
trigger = { type = "combat_start" }

[[boss.phase]]
id = "p2"
name = "P2"
trigger = { type = "timer_expires", timer_id = "second" }

[[boss.phase]]
id = "p3"
name = "P3"
trigger = { type = "time_elapsed", secs = 6.25 }

[[boss.counter]]
id = "ended"
name = "Ended"
increment_on = { type = "any_of", conditions = [
  { type = "timer_expires", timer_id = "first" },
  { type = "timer_expires", timer_id = "second" },
] }

[[boss.timer]]
id = "first"
name = "First"
trigger = { type = "combat_start" }
duration_secs = 2.5
repeats = 1

[[boss.timer]]
id = "second"
name = "Second"
trigger = { type = "timer_expires", timer_id = "first" }
duration_secs = 1.0
"#;

/// The boss is known from the fourth line on, a second into the fight; the last is nine seconds later
fn boss_fight() -> [CombatEvent; 5] {
    let area = "[20:00:00.000] [@Tester#689000000000001|(1.00,2.00,3.00,4.00)|(1000/1000)] [] [] \
                [AreaEntered {836045448953664}: Dxun {833571547775792}] (he3000) <v7.0.0b>";
    let [enter, hit, _] = <[CombatEvent; 3]>::try_from(events()).unwrap();
    let mut entered = LogParser::new(enter.timestamp).parse_line(0, area).expect(area);
    entered.timestamp = enter.timestamp - TimeDelta::seconds(5);
    let mut late_hit = hit.clone();
    late_hit.timestamp += TimeDelta::seconds(9);
    [entered, enter, hit.clone(), hit, late_hit]
}

#[test]
fn timers_that_run_out_between_two_lines_give_the_same_fight_with_and_without_ticks() {
    let lines = boss_fight();

    let fight = |ticks: bool| {
        let mut engine = Engine::new().with_encounters(Encounters::toml(CHAIN).unwrap());
        let mut clock = lines[0].timestamp;
        for line in &lines {
            while ticks && clock < line.timestamp {
                engine.tick(GameTime::from_log(clock));
                clock += TimeDelta::milliseconds(70);
            }
            engine.push(line.clone());
        }
        let mechanics = &engine.cache().current_encounter().mechanics;
        (mechanics.phases_seen.clone(), mechanics.get_counter("ended"))
    };
    let seen: Vec<(String, f32)> = [("p1", 1.0), ("p2", 3.5), ("p3", 6.25)]
        .map(|(phase, secs)| (phase.to_string(), secs))
        .to_vec();
    assert_eq!(fight(false), (seen, 4));
    assert_eq!(fight(true), fight(false));
}

#[test]
fn a_counter_moved_by_a_timer_starts_a_shield_and_wins_the_fight() {
    let definition = r#"
[area]
name = "Dxun"
area_id = 833571547775792

[[boss]]
id = "b"
name = "B"
victory_trigger = { type = "counter_reaches", counter_id = "ended", value = 1 }

[[boss.entities]]
name = "B"
ids = [111]
is_boss = true

[[boss.entities.shields]]
label = "S"
total = 500
start_trigger = { type = "counter_reaches", counter_id = "ended", value = 1 }
end_trigger = { type = "never" }

[[boss.counter]]
id = "ended"
name = "Ended"
increment_on = { type = "timer_expires", timer_id = "first" }

[[boss.timer]]
id = "first"
name = "First"
trigger = { type = "combat_start" }
duration_secs = 2.5
"#;
    let mut engine = Engine::new().with_encounters(Encounters::toml(definition).unwrap());
    let lines = boss_fight();
    let ended = lines[1].timestamp + TimeDelta::milliseconds(2500);
    for line in lines {
        engine.push(line);
    }
    let encounter = engine.cache().current_encounter();
    assert_eq!(
        encounter.mechanics.boss_shields.values().collect::<Vec<_>>(),
        [&(500, 500)]
    );
    assert_eq!(encounter.lifecycle.victory_triggered_at, Some(ended));
}
