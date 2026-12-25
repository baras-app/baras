//! A saved preference is found by its key: one that changes loses what the player set

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use super::TimerPreferences;
use crate::dsl::loader::definition_files;
use crate::dsl::{BossEncounterDefinition, Layers};
use crate::timers::definition::{BossRef, LoadedTimer};

/// Area id, boss id, timer id and key of every bundled timer on 2026-12-24
const KEYS: &str = include_str!("bundled_keys.tsv");

/// (timer id, key)
fn keys(boss: &BossEncounterDefinition) -> Vec<(String, String)> {
    let boss_ref = Arc::new(BossRef::of(boss));
    boss.timers
        .iter()
        .map(|timer| {
            let def = LoadedTimer::new(timer.clone(), Arc::clone(&boss_ref));
            (timer.id.clone(), TimerPreferences::key_for_definition(&def))
        })
        .collect()
}

#[test]
fn bundled_timers_keep_their_keys() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/encounters");
    let mut now = HashMap::new();
    for boss in definition_files(&dir)
        .unwrap()
        .iter()
        .flat_map(|file| Layers::read([file]).bosses)
    {
        for (timer, key) in keys(&boss) {
            now.insert((boss.area_id, boss.id.clone(), timer), key);
        }
    }
    let mut compared = 0;
    for line in KEYS.lines() {
        let [area, boss, timer, key] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };
        let id = (area.parse::<i64>().unwrap(), boss.to_string(), timer.to_string());
        // Timers removed since the list was made have nothing to compare
        if let Some(now) = now.get(&id) {
            assert_eq!(now, key);
            compared += 1;
        }
    }
    assert!(compared > 1000, "only {compared} timers compared");
}

#[test]
fn a_key_is_made_of_the_area_the_boss_name_and_the_timer_id() {
    let boss = |area: &str| -> BossEncounterDefinition {
        toml::from_str(&format!(
            r#"
            id = "hk_47"
            name = "HK 47"
            area_name = "{area}"
            [[timer]]
            id = "Big Hit"
            name = "Hit"
            display_text = "Shown"
            trigger = {{ type = "combat_start" }}
            [[timer]]
            id = "other"
            name = "Hit"
            trigger = {{ type = "combat_start" }}
            "#
        ))
        .unwrap()
    };
    let keys_in = |area| keys(&boss(area)).into_iter().map(|(_, key)| key).collect::<Vec<_>>();
    assert_eq!(
        keys_in("The Foundry"),
        ["the_foundry.hk_47.big_hit", "the_foundry.hk_47.other"]
    );
    assert_eq!(
        keys_in("Elsewhere"),
        ["elsewhere.hk_47.big_hit", "elsewhere.hk_47.other"]
    );
    assert_eq!(keys_in(""), [".hk_47.big_hit", ".hk_47.other"]);
}
