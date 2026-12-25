//! Area definitions install in one step

use super::Session;
use crate::dsl::{AreaDefinitions, BossEncounterDefinition, LoadedBoss, OperationTimerStart, TrashCombatEnd};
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

fn cache_in(area_id: i64) -> Session {
    let mut cache = Session::default();
    cache.current_area.area_id = area_id;
    cache
}

#[test]
fn install_sets_bosses_and_both_rules() {
    let mut cache = cache_in(AREA);
    cache.install_area_definitions(AREA, defs(), false);
    assert_eq!(cache.boss_definitions().len(), 1);
    assert_eq!(cache.current_fight().boss_definitions().len(), 1);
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

    assert!(live.current_fight().is_boss_npc(1));
    assert!(!live.current_fight().is_boss_npc(2));
}

#[test]
fn entry_rearms_and_edit_reload_keeps_a_fired_start() {
    let at = GameTime::from_iso("2026-12-18T20:00:00").unwrap();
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
