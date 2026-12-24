//! Pull deaths are only the deaths inside combat: a player who jumps off to
//! reset at the checkpoint between pulls is not a death in the next pull.

use chrono::NaiveDateTime;

use super::deaths::pull_deaths;
use super::{PlayerInfo, set_entity_death, update_entity_hp};
use crate::combat_log::EntityType;
use crate::encounter::{CombatEncounter, EncounterState};

fn t(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(&format!("2026-11-27T{s}"), "%Y-%m-%dT%H:%M:%S").unwrap()
}

fn encounter() -> CombatEncounter {
    let mut enc = CombatEncounter::with_player(
        1,
        PlayerInfo {
            id: 7,
            ..Default::default()
        },
    );
    enc.roster.players.insert(
        8,
        PlayerInfo {
            id: 8,
            ..Default::default()
        },
    );
    enc
}

#[test]
fn death_before_combat_is_not_a_pull_death() {
    let mut enc = encounter();
    // Waiting for the pull: someone jumps off to reset at the checkpoint
    set_entity_death(&mut enc, 8, &EntityType::Player, t("20:00:00"), 0);
    enc.lifecycle.state = EncounterState::InCombat;
    enc.lifecycle.enter_combat_time = Some(t("20:00:30"));
    set_entity_death(&mut enc, 7, &EntityType::Player, t("20:01:00"), 0);
    let ids: Vec<i64> = enc.roster.deaths.iter().map(|d| d.0).collect();
    assert_eq!(ids, vec![7]);
}

#[test]
fn death_after_combat_exit_is_not_a_pull_death() {
    let mut enc = encounter();
    enc.lifecycle.state = EncounterState::InCombat;
    enc.lifecycle.enter_combat_time = Some(t("20:00:00"));
    set_entity_death(&mut enc, 7, &EntityType::Player, t("20:01:00"), 0);
    // Grace window after the exit: a trailing death is out of combat
    enc.lifecycle.exit_combat_time = Some(t("20:02:00"));
    enc.lifecycle.state = EncounterState::PostCombat {
        exit_time: t("20:02:00"),
    };
    set_entity_death(&mut enc, 8, &EntityType::Player, t("20:02:02"), 0);
    let ids: Vec<i64> = enc.roster.deaths.iter().map(|d| d.0).collect();
    assert_eq!(ids, vec![7]);
}

#[test]
fn death_after_the_kill_is_not_a_pull_death() {
    let mut enc = encounter();
    enc.lifecycle.state = EncounterState::InCombat;
    enc.lifecycle.enter_combat_time = Some(t("20:00:00"));
    set_entity_death(&mut enc, 7, &EntityType::Player, t("20:01:00"), 0);
    enc.roster.set_entity_alive(7, &EntityType::Player);
    enc.lifecycle.victory_triggered_at = Some(t("20:02:00"));
    set_entity_death(&mut enc, 7, &EntityType::Player, t("20:03:00"), 0);
    let secs: Vec<f32> = pull_deaths(&enc).map(|d| d.1).collect();
    assert_eq!(secs, vec![60.0]);
}

#[test]
fn a_death_out_of_combat_does_not_overwrite_an_earlier_one() {
    let mut enc = encounter();
    enc.lifecycle.state = EncounterState::InCombat;
    enc.lifecycle.enter_combat_time = Some(t("20:00:00"));
    set_entity_death(&mut enc, 7, &EntityType::Player, t("20:01:00"), 0);
    enc.roster.set_entity_alive(7, &EntityType::Player);
    enc.lifecycle.state = EncounterState::PostCombat {
        exit_time: t("20:02:00"),
    };
    // Logged twice: 0 HP seen, then the death line
    set_entity_death(&mut enc, 7, &EntityType::Player, t("20:02:01"), 0);
    set_entity_death(&mut enc, 7, &EntityType::Player, t("20:02:02"), 9);
    assert_eq!(enc.roster.deaths, vec![(7, 60.0, 0)]);
}

#[test]
fn dying_again_after_a_medcenter_revive_is_a_second_death() {
    let mut enc = encounter();
    enc.lifecycle.state = EncounterState::InCombat;
    enc.lifecycle.enter_combat_time = Some(t("20:00:00"));
    set_entity_death(&mut enc, 8, &EntityType::Player, t("20:01:00"), 0);
    enc.roster.players.get_mut(&8).unwrap().received_revive_immunity = true;
    enc.roster.set_entity_alive(8, &EntityType::Player);
    set_entity_death(&mut enc, 8, &EntityType::Player, t("20:02:00"), 9);
    assert_eq!(enc.roster.deaths, vec![(8, 60.0, 0), (8, 120.0, 9)]);
}

#[test]
fn lowest_hp_counts_only_in_combat() {
    use super::NpcInfo;
    let mut enc = encounter();
    enc.roster.npcs.insert(
        50,
        NpcInfo {
            log_id: 50,
            max_hp: 100,
            current_hp: 100,
            ..Default::default()
        },
    );
    // A trailing line from the last pull reaches the waiting encounter
    update_entity_hp(&mut enc, 50, 9, 100, t("19:59:50"));
    assert_eq!(enc.roster.npcs[&50].lowest_hp_pct, 100.0);

    enc.lifecycle.state = EncounterState::InCombat;
    enc.lifecycle.enter_combat_time = Some(t("20:00:00"));
    update_entity_hp(&mut enc, 50, 100, 100, t("20:00:01"));
    update_entity_hp(&mut enc, 50, 40, 100, t("20:01:30"));
    assert_eq!(enc.roster.npcs[&50].lowest_hp_pct, 40.0);
    assert_eq!(enc.roster.npcs[&50].lowest_hp_at_secs, 90.0);

    enc.lifecycle.state = EncounterState::PostCombat {
        exit_time: t("20:02:00"),
    };
    update_entity_hp(&mut enc, 50, 5, 100, t("20:02:01"));
    assert_eq!(enc.roster.npcs[&50].lowest_hp_pct, 40.0);
}
