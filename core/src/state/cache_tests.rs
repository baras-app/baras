//! Area definitions install in one step, and a restore keeps a start the worker already recorded

use baras_types::history::TimerStart;

use super::SessionCache;
use crate::dsl::{AreaDefinitions, BossEncounterDefinition, LoadedBoss, OperationTimerStart, TrashCombatEnd};
use crate::encounter::summary::EncounterSummary;

const AREA: i64 = 833571547775792;
const OTHER_AREA: i64 = 137438989504;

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

#[test]
fn restore_marks_fired_only_for_a_crossing_in_this_instance() {
    let restored = |starts: Vec<TimerStart>| {
        let mut cache = cache_in(AREA);
        cache.encounter_history.add(EncounterSummary {
            instance_entered: Some("2026-12-18T20:00:00".to_string()),
            ..Default::default()
        });
        cache.timer_starts = starts;
        cache.install_area_definitions(AREA, defs(), false);
        cache.restore_timer_start_fired();
        cache.pending_timer_start().is_some()
    };
    assert!(
        !restored(vec![start(AREA, "2026-12-18T20:05:00")]),
        "crossing in this instance"
    );
    assert!(
        restored(vec![start(AREA, "2026-12-18T19:30:00")]),
        "crossing in an earlier instance"
    );
    assert!(
        restored(vec![start(OTHER_AREA, "2026-12-18T20:05:00")]),
        "crossing in another area"
    );
    assert!(restored(Vec::new()), "no crossing");
}
