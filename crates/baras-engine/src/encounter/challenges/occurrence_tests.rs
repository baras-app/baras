use std::collections::HashMap;

use chrono::{NaiveDate, NaiveDateTime};

use super::ChallengeTracker;
use crate::dsl::{ChallengeCondition, ChallengeDefinition, ChallengeMetric, ComparisonOp};
use crate::encounter::matching::{ChallengeContext, EntityInfo};

fn at(secs: i64) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, 2)
        .unwrap()
        .and_hms_opt(20, 0, 0)
        .unwrap()
        + chrono::Duration::seconds(secs)
}

fn def(conditions: Vec<ChallengeCondition>, per_occurrence: bool) -> ChallengeDefinition {
    ChallengeDefinition {
        id: "c".into(),
        name: "C".into(),
        display_text: None,
        description: None,
        metric: ChallengeMetric::Damage,
        conditions,
        enabled: true,
        color: None,
        columns: Default::default(),
        difficulties: vec![],
        per_occurrence,
        personal_best: true,
        parsely: None,
    }
}

fn phase(ids: &[&str]) -> ChallengeCondition {
    ChallengeCondition::Phase {
        phase_ids: ids.iter().map(|s| s.to_string()).collect(),
    }
}

fn counter_on() -> ChallengeCondition {
    ChallengeCondition::Counter {
        counter_id: "w".into(),
        operator: ComparisonOp::Eq,
        value: 1,
    }
}

fn tracker(d: ChallengeDefinition) -> ChallengeTracker {
    let mut t = ChallengeTracker::new();
    t.start(vec![d], vec![], vec![], at(0), None);
    t
}

/// Owned context state; `ctx` borrows it
#[derive(Default)]
struct State {
    phase: Option<String>,
    counters: hashbrown::HashMap<String, u32>,
    npcs: hashbrown::HashMap<i64, crate::encounter::roster::NpcInfo>,
}

impl State {
    fn ctx(&self) -> ChallengeContext<'_> {
        ChallengeContext {
            current_phase: self.phase.as_deref(),
            counters: &self.counters,
            npcs: &self.npcs,
            boss_npc_ids: &[],
        }
    }
}

fn hit(t: &mut ChallengeTracker, s: &State, player: i64, amount: i64, secs: i64) {
    let target = EntityInfo {
        entity_id: 9,
        name: "Boss".into(),
        is_player: false,
        is_local_player: false,
        is_current_target: false,
        npc_id: Some(9),
    };
    t.process_damage(
        &s.ctx(),
        &EntityInfo::player(player, "P", false),
        &target,
        1,
        amount,
        0,
        at(secs),
    );
}

fn enter(t: &mut ChallengeTracker, s: &mut State, id: &str, secs: i64) {
    s.phase = Some(id.into());
    t.set_phase(id, at(secs));
}

fn occurrence_values(t: &ChallengeTracker) -> Vec<i64> {
    t.get_value("c").unwrap().occurrences.iter().map(|o| o.value).collect()
}

#[test]
fn phase_occurrences_split_per_entry() {
    let mut t = tracker(def(vec![phase(&["A"])], true));
    let mut s = State::default();
    enter(&mut t, &mut s, "A", 1);
    for i in 0..3 {
        hit(&mut t, &s, 1, 10, 2 + i);
    }
    enter(&mut t, &mut s, "B", 10);
    enter(&mut t, &mut s, "A", 20);
    hit(&mut t, &s, 1, 10, 21);
    hit(&mut t, &s, 1, 10, 22);
    enter(&mut t, &mut s, "B", 30);

    assert_eq!(occurrence_values(&t), vec![30, 20]);
    assert_eq!(t.get_value("c").unwrap().value, 50);
    let occ = &t.get_value("c").unwrap().occurrences;
    assert_eq!(occ[0].duration_secs(at(99)), 9.0);
    assert_eq!(occ[1].duration_secs(at(99)), 10.0);
}

#[test]
fn listed_phase_handoff_is_one_occurrence() {
    let mut t = tracker(def(vec![phase(&["A", "B"])], true));
    let mut s = State::default();
    enter(&mut t, &mut s, "A", 1);
    hit(&mut t, &s, 1, 5, 2);
    enter(&mut t, &mut s, "B", 3);
    hit(&mut t, &s, 1, 5, 4);
    enter(&mut t, &mut s, "C", 5);

    assert_eq!(occurrence_values(&t), vec![10]);
    assert_eq!(t.get_value("c").unwrap().occurrences[0].end, Some(at(5)));
}

#[test]
fn counter_occurrences_split_per_window() {
    let mut t = tracker(def(vec![counter_on()], true));
    let mut s = State::default();
    for (window, (player, amount)) in [(1i64, 7i64), (2, 3)].into_iter().enumerate() {
        let base = window as i64 * 10;
        s.counters.insert("w".into(), 1);
        t.update_condition_tracking(&s.ctx(), at(base));
        hit(&mut t, &s, player, amount, base + 1);
        s.counters.insert("w".into(), 0);
        t.update_condition_tracking(&s.ctx(), at(base + 5));
    }

    let occ = &t.get_value("c").unwrap().occurrences;
    assert_eq!(occ.len(), 2);
    assert_eq!(occ[0].by_player, HashMap::from([(1, 7)]));
    assert_eq!(occ[1].by_player, HashMap::from([(2, 3)]));
}

#[test]
fn flip_event_contribution_counts() {
    let mut t = tracker(def(vec![counter_on()], true));
    let mut s = State::default();
    s.counters.insert("w".into(), 1);
    // The event that flips the counter is counted before condition tracking runs
    hit(&mut t, &s, 1, 4, 1);
    t.update_condition_tracking(&s.ctx(), at(1));
    hit(&mut t, &s, 1, 6, 2);

    assert_eq!(occurrence_values(&t), vec![10]);
}

#[test]
fn unflagged_has_no_occurrences() {
    let mut t = tracker(def(vec![phase(&["A"])], false));
    let mut s = State::default();
    enter(&mut t, &mut s, "A", 1);
    hit(&mut t, &s, 1, 50, 2);
    enter(&mut t, &mut s, "B", 3);

    assert!(t.get_value("c").unwrap().occurrences.is_empty());
    assert_eq!(t.get_value("c").unwrap().value, 50);
}

#[test]
fn no_window_opens_after_finalize() {
    let mut t = tracker(def(vec![counter_on()], true));
    let mut s = State::default();
    s.counters.insert("w".into(), 1);
    t.update_condition_tracking(&s.ctx(), at(1));
    hit(&mut t, &s, 1, 10, 2);
    t.finalize(at(5), 5.0);
    // Scope still active after the kill: the death line and trailing hits
    t.update_condition_tracking(&s.ctx(), at(6));
    hit(&mut t, &s, 1, 5, 6);

    assert_eq!(occurrence_values(&t), vec![15]);
    assert!(t.get_value("c").unwrap().occurrences[0].end.is_some());
}

#[test]
fn a_wipe_keeps_nothing_from_after_its_end() {
    let mut t = tracker(def(vec![counter_on()], true));
    let mut s = State::default();
    s.counters.insert("w".into(), 1);
    t.update_condition_tracking(&s.ctx(), at(1));
    hit(&mut t, &s, 1, 10, 2);
    t.finalize(at(5), 5.0);
    t.extend_finalized(at(8));
    hit(&mut t, &s, 1, 5, 8);
    t.drop_after_exit();

    let v = t.snapshot().remove(0);
    assert_eq!((v.value, v.duration_secs), (10, 4.0));
}

#[test]
fn a_fight_that_goes_on_after_an_exit_keeps_its_window_and_clock() {
    let mut t = tracker(def(vec![phase(&["A"])], true));
    let mut s = State::default();
    enter(&mut t, &mut s, "A", 10);
    hit(&mut t, &s, 1, 10, 12);
    t.finalize(at(20), 20.0);
    t.resume();
    hit(&mut t, &s, 1, 5, 25);
    t.finalize(at(60), 60.0);

    let v = t.snapshot().remove(0);
    assert_eq!(v.duration_secs, 50.0);
    assert_eq!(occurrence_values(&t), vec![15]);
    assert_eq!(v.occurrences[0].end, Some(at(60)));
}

#[test]
fn same_timestamp_open_close_keeps_sum() {
    let mut t = tracker(def(vec![counter_on()], true));
    let mut s = State::default();
    s.counters.insert("w".into(), 1);
    hit(&mut t, &s, 1, 3, 1);
    t.update_condition_tracking(&s.ctx(), at(1));
    s.counters.insert("w".into(), 0);
    t.update_condition_tracking(&s.ctx(), at(1));

    let v = t.get_value("c").unwrap();
    assert_eq!(v.occurrences.len(), 1);
    assert_eq!(occurrence_values(&t).iter().sum::<i64>(), v.value);
}

#[test]
fn counter_window_open_at_kill_keeps_its_duration() {
    let mut t = tracker(def(vec![counter_on()], false));
    let mut s = State::default();
    s.counters.insert("w".into(), 1);
    t.update_condition_tracking(&s.ctx(), at(60));
    hit(&mut t, &s, 1, 10, 61);
    // The kill ends combat with the window still open; a trailing hit follows
    t.finalize(at(100), 100.0);
    t.extend_finalized(at(101));

    let v = t.snapshot().into_iter().find(|v| v.id == "c").unwrap();
    assert_eq!(v.duration_secs, 41.0);
}
