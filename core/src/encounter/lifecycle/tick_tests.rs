//! The tick runs only in the live app, so log comparisons never exercise it.

use chrono::NaiveDateTime;

use super::{EncounterState, EndReason, end_open_combat, open_grace_window, tick_combat_state};
use crate::dsl::{BossEncounterDefinition, LoadedBoss};
use crate::signal_processor::GameSignal;
use crate::state::SessionCache;

/// The Civil War (Alderaan)
const WARZONE_AREA_ID: i64 = 137438956902;

fn t(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(&format!("2026-12-18T{s}"), "%Y-%m-%dT%H:%M:%S").unwrap()
}

fn in_combat() -> SessionCache {
    let mut cache = SessionCache::default();
    let enc = cache.current_encounter_mut();
    enc.lifecycle.state = EncounterState::InCombat;
    enc.lifecycle.enter_combat_time = Some(t("20:00:00"));
    cache
}

fn in_combat_on_hold_boss() -> SessionCache {
    let mut cache = SessionCache::default();
    cache.load_boss_definitions(
        vec![LoadedBoss::new(BossEncounterDefinition {
            hold_combat_until_victory: true,
            ..Default::default()
        })],
        true,
    );
    let enc = cache.current_encounter_mut();
    enc.ident.set_active_boss_idx(Some(0));
    enc.lifecycle.state = EncounterState::InCombat;
    enc.lifecycle.enter_combat_time = Some(t("20:00:00"));
    cache
}

fn ended(signals: &[GameSignal]) -> Option<(NaiveDateTime, bool)> {
    match signals {
        [GameSignal::CombatEnded { timestamp, success, .. }] => Some((*timestamp, *success)),
        _ => None,
    }
}

#[test]
fn grace_window_running_out_ends_the_pull_at_its_exit() {
    let mut cache = in_combat();
    let pull_id = cache.current_encounter().id;
    open_grace_window(cache.current_encounter_mut(), t("20:05:00"));

    // Trash grace is one second: still inside it
    assert!(tick_combat_state(&mut cache, t("20:05:01")).is_empty());
    assert_eq!(cache.current_encounter().id, pull_id);

    let signals = tick_combat_state(&mut cache, t("20:05:02"));
    assert_eq!(ended(&signals).map(|e| e.0), Some(t("20:05:00")));
    assert_ne!(cache.current_encounter().id, pull_id);
    assert_eq!(cache.current_encounter().lifecycle.state, EncounterState::NotStarted);
    // The next pull does not inherit the window
    assert_eq!(cache.current_encounter().lifecycle.grace_exit, None);
}

#[test]
fn a_log_that_stops_inside_the_grace_window_keeps_its_last_pull() {
    let mut cache = in_combat();
    open_grace_window(cache.current_encounter_mut(), t("20:05:00"));

    let signal = end_open_combat(&mut cache, t("20:05:01"));
    assert_eq!(ended(signal.as_slice()).map(|e| e.0), Some(t("20:05:00")));
    assert_eq!(cache.current_encounter().lifecycle.state, EncounterState::NotStarted);
}

#[test]
fn grace_window_of_a_corrected_exit_is_dropped_without_ending() {
    let mut cache = in_combat();
    open_grace_window(cache.current_encounter_mut(), t("20:05:00"));
    // An EnterCombat inside the window put the pull back in combat
    let enc = cache.current_encounter_mut();
    enc.lifecycle.state = EncounterState::InCombat;
    enc.lifecycle.exit_combat_time = None;

    assert!(tick_combat_state(&mut cache, t("20:05:10")).is_empty());
    let enc = cache.current_encounter();
    assert_eq!(enc.lifecycle.state, EncounterState::InCombat);
    assert_eq!(enc.lifecycle.grace_exit, None);
}

#[test]
fn a_minute_without_damage_ends_the_pull_at_the_last_damage() {
    let mut cache = in_combat();
    cache.current_encounter_mut().lifecycle.last_damage_time = Some(t("20:03:00"));

    assert!(tick_combat_state(&mut cache, t("20:03:59")).is_empty());
    let signals = tick_combat_state(&mut cache, t("20:04:00"));
    assert_eq!(ended(&signals).map(|e| e.0), Some(t("20:03:00")));
}

#[test]
fn a_timed_out_pull_drops_the_deaths_after_its_end() {
    let mut cache = in_combat();
    let enc = cache.current_encounter_mut();
    enc.lifecycle.last_damage_time = Some(t("20:03:00"));
    // The last hit's late Death line, and a jump off the ledge half a minute later
    enc.roster.deaths = vec![(7, 182.0, 0), (8, 210.0, 0)];

    assert!(ended(&tick_combat_state(&mut cache, t("20:04:00"))).is_some());
    let pull = cache.encounters().next().unwrap();
    assert_eq!(pull.roster.deaths, vec![(7, 182.0, 0)]);
}

#[test]
fn hold_until_victory_boss_never_times_out_on_quiet() {
    let mut cache = in_combat_on_hold_boss();
    cache.current_encounter_mut().lifecycle.last_damage_time = Some(t("20:03:00"));

    assert!(tick_combat_state(&mut cache, t("20:30:00")).is_empty());
    assert_eq!(cache.current_encounter().lifecycle.state, EncounterState::InCombat);
}

#[test]
fn medcenter_revive_on_a_hold_until_victory_boss_ends_the_pull_as_a_wipe() {
    let mut cache = in_combat_on_hold_boss();
    cache.current_encounter_mut().revives.immunity_time = Some(t("20:10:00"));

    assert!(tick_combat_state(&mut cache, t("20:10:04")).is_empty());
    let signals = tick_combat_state(&mut cache, t("20:10:05"));
    assert_eq!(ended(&signals), Some((t("20:10:00"), false)));
    let pull = cache.encounters().next().unwrap();
    assert_eq!(pull.lifecycle.ended, Some(EndReason::ReviveTimeout));
}

#[test]
fn medcenter_revive_after_victory_does_not_end_the_pull() {
    let mut cache = in_combat_on_hold_boss();
    let enc = cache.current_encounter_mut();
    enc.lifecycle.victory_triggered = true;
    enc.revives.immunity_time = Some(t("20:10:00"));

    assert!(tick_combat_state(&mut cache, t("20:10:30")).is_empty());
}

#[test]
fn nothing_ends_between_pulls() {
    let mut cache = SessionCache::default();
    // Leftovers from waiting at the checkpoint must not start or end anything
    let enc = cache.current_encounter_mut();
    enc.lifecycle.last_damage_time = Some(t("20:00:00"));
    enc.revives.immunity_time = Some(t("20:00:00"));
    enc.revives.ooc_revive_time = Some(t("20:00:00"));

    assert!(tick_combat_state(&mut cache, t("20:30:00")).is_empty());
    assert_eq!(cache.current_encounter().lifecycle.state, EncounterState::NotStarted);
}

#[test]
fn warzone_match_has_no_wall_clock_end() {
    let mut cache = in_combat();
    let enc = cache.current_encounter_mut();
    enc.ident.area_id = Some(WARZONE_AREA_ID);
    assert!(enc.is_warzone(), "fixture area must be a warzone");
    enc.lifecycle.last_damage_time = Some(t("20:03:00"));
    enc.revives.immunity_time = Some(t("20:03:00"));

    assert!(tick_combat_state(&mut cache, t("20:30:00")).is_empty());
}
