//! Area definitions install in one step, and an operation runs from its start in the instance being played

use baras_types::history::{InstanceVisit, TimerStart};

use super::instances::LiveInstance;
use super::{InstanceLineage, SessionCache};
use crate::dsl::{AreaDefinitions, BossEncounterDefinition, LoadedBoss, OperationTimerStart, TrashCombatEnd};
use crate::encounter::PhaseType;
use crate::encounter::summary::FinishedFight;
use crate::game_time::GameTime;

const AREA: i64 = 833571547775792;

fn defs() -> AreaDefinitions {
    AreaDefinitions {
        bosses: vec![LoadedBoss::new(BossEncounterDefinition::default())],
        timer_start: Some(OperationTimerStart {
            difficulties: Vec::new(),
            position: Vec::new(),
        }),
        combat_end: Some(TrashCombatEnd {
            difficulties: Vec::new(),
            final_kills: vec![1],
            lingering: Vec::new(),
        }),
    }
}

fn cache_in(area_id: i64) -> SessionCache {
    let mut cache = SessionCache::default();
    cache.current_area.area_id = area_id;
    cache
}

fn start(area_id: i64, time: &str) -> TimerStart {
    TimerStart {
        area_id,
        difficulty_id: 0,
        time: time.to_string(),
    }
}

#[test]
fn install_sets_bosses_and_both_rules() {
    let mut cache = cache_in(AREA);
    cache.install_area_definitions(AREA, defs(), false);
    assert_eq!(cache.boss_definitions().len(), 1);
    assert_eq!(cache.current_encounter().boss_definitions().len(), 1);
    assert!(cache.pending_timer_start().is_some());
    assert!(cache.combat_end().is_some());
}

#[test]
fn a_second_session_keeps_its_boss_list_to_itself() {
    let boss = |id: i64| {
        let toml = format!("id = 'b'\nname = 'B'\n[[entities]]\nname = 'B'\nids = [{id}]\nis_boss = true");
        LoadedBoss::new(toml::from_str(&toml).unwrap())
    };
    let mut live = cache_in(AREA);
    live.load_boss_definitions(vec![boss(1)], false);
    let mut replay = cache_in(AREA);
    replay.load_boss_definitions(vec![boss(2)], false);

    assert!(live.current_encounter().is_boss_npc(1));
    assert!(!live.current_encounter().is_boss_npc(2));
}

#[test]
fn entry_rearms_and_edit_reload_keeps_a_fired_start() {
    let at = chrono::NaiveDateTime::parse_from_str("2026-12-18T20:00:00", "%Y-%m-%dT%H:%M:%S").unwrap();
    let mut cache = cache_in(AREA);
    cache.install_area_definitions(AREA, defs(), false);
    cache.mark_timer_start_fired(at);

    cache.install_area_definitions(AREA, defs(), true);
    assert!(
        cache.pending_timer_start().is_none(),
        "edit reload re-armed a fired start"
    );

    cache.install_area_definitions(AREA, defs(), false);
    assert!(cache.pending_timer_start().is_some(), "area entry kept the old start");
}

// ═══════════════════════════════════════════════════════════════════════════
// Run clock start
// ═══════════════════════════════════════════════════════════════════════════

const HM: i64 = crate::game_data::difficulty_id::VETERAN_8;

fn time(iso: &str) -> chrono::NaiveDateTime {
    chrono::NaiveDateTime::parse_from_str(iso, "%Y-%m-%dT%H:%M:%S").unwrap()
}

fn visit(area_id: i64, entered: &str) -> InstanceVisit {
    InstanceVisit {
        area_id,
        difficulty_id: HM,
        entered: entered.to_string(),
        ..Default::default()
    }
}

fn pull(area_id: i64, instance_entered: &str, start: &str) -> FinishedFight {
    FinishedFight {
        kind: PhaseType::Raid,
        area_id,
        instance_entered: Some(GameTime::from_log(time(instance_entered))),
        started_at: GameTime::from_log(time(start)),
        ..Default::default()
    }
}

/// `judged`: index of the visit the instance being played was last seen in
fn in_op(
    entered: &str,
    visits: Vec<InstanceVisit>,
    judged: Option<usize>,
    pulls: Vec<FinishedFight>,
    starts: Vec<TimerStart>,
) -> SessionCache {
    let mut cache = cache_in(AREA);
    cache.current_area.difficulty_id = HM;
    cache.current_area.entered_at = Some(time(entered));
    cache.instances.lineage = judged.map(|judged| LiveInstance {
        judged,
        facts: InstanceLineage::default(),
        entered: visits[judged].entered.clone(),
        opens_section: false,
    });
    cache.instances.visits = visits;
    for summary in pulls {
        cache.encounter_history.add(summary);
    }
    cache.instances.timer_starts = starts;
    cache
}

#[test]
fn operation_runs_from_its_crossing_in_this_instance() {
    let cache = in_op(
        "2026-12-18T20:00:00",
        vec![visit(AREA, "2026-12-18T19:00:00"), visit(AREA, "2026-12-18T20:00:00")],
        Some(1),
        vec![
            pull(AREA, "2026-12-18T19:00:00", "2026-12-18T19:10:00"),
            pull(AREA, "2026-12-18T20:00:00", "2026-12-18T20:10:00"),
        ],
        vec![start(AREA, "2026-12-18T19:01:00"), start(AREA, "2026-12-18T20:02:00")],
    );
    assert_eq!(cache.recorded_run_start(), Some(time("2026-12-18T20:02:00")));
}

#[test]
fn operation_crossed_and_restarted_before_any_fight() {
    let cache = in_op(
        "2026-12-18T21:00:00",
        vec![visit(AREA, "2026-12-18T21:00:00")],
        None,
        Vec::new(),
        vec![start(AREA, "2026-12-18T21:02:00")],
    );
    assert_eq!(cache.recorded_run_start(), Some(time("2026-12-18T21:02:00")));
}

#[test]
fn operation_return_before_any_fight_since() {
    // Nothing judged the return yet: same area and difficulty reads as a return
    let cache = in_op(
        "2026-12-18T20:30:00",
        vec![visit(AREA, "2026-12-18T20:00:00"), visit(AREA, "2026-12-18T20:30:00")],
        Some(0),
        vec![pull(AREA, "2026-12-18T20:00:00", "2026-12-18T20:10:00")],
        vec![start(AREA, "2026-12-18T20:01:00")],
    );
    assert_eq!(cache.recorded_run_start(), Some(time("2026-12-18T20:01:00")));
}
