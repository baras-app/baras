//! Which fight the overlays show: the newest, or the one picked in the Data Explorer

use std::path::{Path, PathBuf};

use baras_engine::dsl::{ChallengeDefinition, build_area_index, load_area_definitions};
use baras_engine::fight::summary::FinishedFight;
use baras_engine::log::LogPosition;
use baras_engine::{Checkpoint, Encounters, Engine, Log};
use baras_types::Discipline;
use baras_types::difficulty_id::MASTER_8;
use serde_json::json;

use super::{CombatData, shown_data};
use crate::service::LiveSession;

/// Two pulls of Pylons
const LOG: &str = "ev_pylons_false_start_then_kill.txt";
const FIRST_DAY: &str = "2026-01-26";
const NEXT_DAY: &str = "2026-01-27";

const DREAD_PALACE: i64 = 137438993410;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn challenge(id: &str, enabled: bool) -> ChallengeDefinition {
    serde_json::from_value(json!({ "id": id, "name": id, "metric": "damage", "enabled": enabled })).unwrap()
}

/// The bundled ones, with a challenge the user left on and one they switched off
fn encounters() -> Encounters {
    let index = build_area_index(&repo().join("definitions/encounters"), None).unwrap();
    Encounters::from_loader(move |area_id| {
        let mut area = load_area_definitions(&index, area_id)?;
        for boss in &mut area.bosses {
            boss.def.challenges = vec![challenge("on", true), challenge("off", false)];
        }
        Some(area)
    })
}

fn session() -> LiveSession {
    let engine = Engine::new().with_encounters(encounters());
    LiveSession::new(PathBuf::new(), PathBuf::new(), engine, true)
}

/// Stops after the line `until` says yes to. Returns where the last pull ended
fn play(session: &mut LiveSession, day: &str, until: impl Fn(&LiveSession) -> bool) -> Option<Checkpoint> {
    let folder = tempfile::tempdir().unwrap();
    let log = folder.path().join(format!("combat_{day}_11_00_00_000000.txt"));
    std::fs::copy(repo().join("test-log-files/fixtures").join(LOG), &log).unwrap();

    let mut checkpoint = None;
    let start = LogPosition { byte: 0, line: 0 };
    for event in Log::open(&log).unwrap().events().unwrap() {
        session.live_line(event.unwrap(), &mut |engine, step| {
            if let Some(closed) = step.closed {
                checkpoint = Some(engine.checkpoint(closed.opening, start, None));
            }
        });
        if until(session) {
            return checkpoint;
        }
    }
    session.finish(&mut |engine, step| {
        if let Some(closed) = step.closed {
            checkpoint = Some(engine.checkpoint(closed.opening, start, None));
        }
    });
    checkpoint
}

fn played() -> LiveSession {
    let mut session = session();
    play(&mut session, FIRST_DAY, |_| false);
    assert_eq!(session.fights().len(), 2, "the log has two pulls");
    session
}

/// As a log just opened: the parse worker read it, and hands over its fights
fn opened(edit: impl Fn(&mut [FinishedFight])) -> LiveSession {
    let mut read = session();
    let checkpoint = play(&mut read, FIRST_DAY, |_| false).unwrap();
    let mut fights = read.fights().to_vec();
    edit(&mut fights);
    let mut session = session();
    session.resume(checkpoint, fights);
    session
}

fn shown(session: &LiveSession) -> CombatData {
    shown_data(session).expect("a fight to show")
}

fn name(session: &LiveSession) -> String {
    shown(session).encounter_name.unwrap()
}

#[test]
fn the_newest_fight_shows_until_one_is_picked() {
    for mut session in [played(), opened(|_| {})] {
        assert_eq!(name(&session), "Pylons - 2");

        assert!(session.pick_fight(0));

        let first = session.fights()[0].clone();
        let data = shown(&session);
        assert_eq!(data.encounter_name.as_deref(), Some("Pylons - 1"));
        assert_eq!(data.encounter_count, 1);
        assert_eq!(data.encounter_time_secs, first.duration_seconds as u64);
        assert_eq!(data.metrics, first.players);
        assert_eq!(data.to_personal_stats().unwrap().encounter_time_secs, 84);
    }
}

#[test]
fn picking_the_newest_shows_it_as_before() {
    for mut session in [played(), opened(|_| {})] {
        let before = shown(&session);
        session.pick_fight(0);

        assert!(session.pick_fight(1));

        let after = shown(&session);
        assert_eq!(format!("{after:?}"), format!("{before:?}"));
    }
}

#[test]
fn an_unknown_fight_changes_nothing() {
    let mut session = played();
    session.pick_fight(0);

    assert!(!session.pick_fight(99));

    assert_eq!(name(&session), "Pylons - 1");
}

#[test]
fn a_new_fight_drops_the_pick_for_good() {
    let mut session = opened(|_| {});
    session.pick_fight(0);
    assert_eq!(name(&session), "Pylons - 1");

    play(&mut session, NEXT_DAY, |session| {
        session.fight().is_some_and(|fight| fight.duration_ms() > 0)
    });
    assert_eq!(shown(&session).encounter_count, 3, "live again");

    session.finish(&mut |_, _| {});
    assert_eq!(session.fights().len(), 3);
    assert_eq!(shown(&session).encounter_count, 3, "and still after it");
}

#[test]
fn a_pick_in_combat_is_ignored() {
    let mut session = session();
    play(&mut session, FIRST_DAY, |session| {
        session.fights().len() == 1 && session.fight().is_some_and(|fight| fight.duration_ms() > 0)
    });

    assert!(!session.pick_fight(0));
    assert_eq!(shown(&session).encounter_count, 2);

    session.finish(&mut |_, _| {});
    assert_eq!(shown(&session).encounter_count, 2, "also once it is over");
}

/// The player has moved on and changed discipline since
#[test]
fn difficulty_and_discipline_are_those_of_the_picked_fight() {
    let mut session = opened(|fights| {
        let me = 689501433836004;
        let first = &mut fights[0];
        first.difficulty_id = Some(MASTER_8);
        for player in first.players.iter_mut().filter(|player| player.entity_id == me) {
            player.discipline = Some(Discipline::Lightning);
            player.discipline_name = Some("Lightning".into());
        }
    });
    let newest = shown(&session);

    session.pick_fight(0);

    let picked = shown(&session);
    assert_eq!(picked.class_discipline.as_deref(), Some("Lightning"));
    assert_ne!(newest.class_discipline, picked.class_discipline);
    assert_eq!(picked.difficulty.as_deref(), Some("Master 8"));
    assert_ne!(newest.difficulty, picked.difficulty);
}

#[test]
fn a_challenge_switched_off_stays_off_for_an_old_fight() {
    let here = |_: &mut FinishedFight| {};
    // Its definitions are no longer the loaded ones
    let elsewhere = |fight: &mut FinishedFight| {
        fight.area_id = DREAD_PALACE;
        fight.boss_id = Some("bestia".into());
    };
    for fought in [here, elsewhere] {
        let mut session = opened(|fights| {
            fights[0].challenges = fights[1].challenges.clone();
            fought(&mut fights[0]);
        });
        assert!(session.pick_fight(0));

        let entries = shown(&session).challenges.unwrap().entries;
        let mut challenges: Vec<_> = entries.iter().map(|c| (c.name.as_str(), c.enabled)).collect();
        challenges.sort();
        assert_eq!(challenges, [("off", false), ("on", true)]);
    }
}
