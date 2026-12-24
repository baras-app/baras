//! What is on players' disks: old files load, and new ones keep the shape

use serde_json::json;

use super::{HISTORY_VERSION, LogHistory, PullRecord};
use crate::context::GameTime;
use crate::dsl::ChallengeMetric;
use crate::encounter::PhaseType;
use crate::encounter::metrics::PlayerMetrics;
use crate::encounter::summary::{ChallengePlayerSummary, ChallengeSummary, FinishedFight};
use crate::game_data::Discipline;
use baras_types::ChallengeColumns;
use baras_types::history::{BossHpRecord, PhaseRef, PullDeath, PullEnd, PullProgress};

fn at(iso: &str) -> GameTime {
    GameTime::from_log(iso.parse().unwrap())
}

fn load(file: &serde_json::Value) -> super::Loaded {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("combat_x.json");
    std::fs::write(&path, serde_json::to_vec(file).unwrap()).unwrap();
    LogHistory::load(&path).unwrap()
}

#[test]
fn a_file_from_before_the_version_number_loads_with_its_links() {
    let mut player = serde_json::to_value(PlayerMetrics {
        entity_id: 7,
        name: "Vexa".into(),
        discipline: Some(Discipline::Darkness),
        dps: 1000,
        ..Default::default()
    })
    .unwrap();
    for newer in ["crit_damage_pct", "interrupt_casts", "pvp_faction"] {
        player.as_object_mut().unwrap().remove(newer);
    }
    let pull = |start: Option<&str>, success: bool| {
        json!({
            "encounter_id": 3,
            "display_name": "Bestia - 1",
            "encounter_type": "Raid",
            "start_time": start,
            "end_time": "2026-10-01T20:06:30",
            "duration_seconds": 390,
            "success": success,
            "is_warzone": false,
            "area_name": "Dread Palace",
            "difficulty": "8 Player Master",
            "boss_name": "Dread Master Bestia",
            "player_metrics": [player],
            "is_phase_start": true,
            "npc_names": ["Dread Monster (3)"],
            "area_entered_line": null,
            "event_start_line": null,
            "event_end_line": null,
            "challenges": [{
                "name": "Burn",
                "metric": "DamageTaken",
                "total_value": 1000,
                "event_count": 4,
                "duration_secs": 10.0,
                "per_second": 100.0,
                "by_player": [{"entity_id": 7, "name": "Vexa", "value": 1000, "percent": 100.0, "per_second": 100.0}],
                "columns": "TotalPercent"
            }]
        })
    };
    let mut uploaded = pull(Some("2026-10-01T20:00:00"), true);
    uploaded["parsely_link"] = json!("https://parsely.io/parser/view/1");
    let loaded = load(&json!({
        "filename": "combat_2026-10-01_19_00_00_000000.txt",
        "character_name": "Vexa",
        "started_at": "2026-10-01T19:00:00",
        "pulls": [uploaded, pull(None, false)]
    }));

    let history = loaded.history;
    assert_eq!(history.version, 0, "stale, so that it is scanned again");
    let [kill, wipe] = history.pulls.as_slice() else {
        panic!("two pulls")
    };
    let start = super::super::start_ms_of("2026-10-01T20:00:00").unwrap();
    assert_eq!((kill.start_ms, kill.duration_secs), (start, 390));
    assert_eq!((kill.kind, kill.end_reason), (PhaseType::Raid, PullEnd::Kill));
    assert_eq!(kill.roster[0].discipline, Some(Discipline::Darkness));
    assert_eq!(kill.challenges[0].metric, "DamageTaken");
    assert_eq!(kill.challenges[0].by_player, [(7, 1000)]);
    assert_eq!(wipe.end_reason, PullEnd::Unknown);
    assert_eq!(Some(wipe.start_ms), super::super::start_ms_of("2026-10-01T20:06:30"));
    assert_eq!(
        loaded.legacy_parsely,
        [(start, "https://parsely.io/parser/view/1".to_string())]
    );
}

#[test]
fn a_fight_is_written_as_the_released_versions_do() {
    let fight = FinishedFight {
        encounter_id: 3,
        name: "Bestia - 1".into(),
        kind: PhaseType::Raid,
        started_at: at("2026-12-18T20:00:00.750"),
        ended_at: Some(at("2026-12-18T20:06:30.250")),
        duration_seconds: 389,
        duration_ms: 389_500,
        success: true,
        area_name: "Dread Palace".into(),
        area_id: 5,
        server: "he3000".into(),
        difficulty_name: Some("8 Player Master".into()),
        boss_name: Some("Dread Master Bestia".into()),
        players: vec![PlayerMetrics {
            entity_id: 7,
            name: "Vexa".into(),
            discipline: Some(Discipline::Darkness),
            discipline_name: Some("Darkness".into()),
            item_rating: Some(350),
            dps: 1000,
            total_damage: 389_500,
            damage_crit_pct: 25.5,
            ..Default::default()
        }],
        challenges: vec![ChallengeSummary {
            id: "burn".into(),
            name: "Burn".into(),
            metric: ChallengeMetric::DamageTaken,
            total_value: 1000,
            event_count: 4,
            duration_secs: 10.0,
            per_second: Some(100.0),
            by_player: vec![ChallengePlayerSummary {
                entity_id: 7,
                name: "Vexa".into(),
                value: 1000,
                percent: 100.0,
                per_second: Some(100.0),
            }],
            columns: ChallengeColumns::TotalPercent,
            color: None,
            occurrences: Vec::new(),
            personal_best: false,
        }],
        progress: Some(PullProgress {
            bosses: vec![BossHpRecord {
                name: "Dread Master Bestia".into(),
                npc_id: 11,
                lowest_pct: 0.0,
                lowest_at_secs: 389.5,
                last_pct: 0.0,
                dead: true,
            }],
            phase_reached: Some(PhaseRef {
                id: "p2".into(),
                name: "Burn".into(),
                index: 1,
            }),
            phases_seen: vec![("p1".into(), 0.0), ("p2".into(), 200.5)],
        }),
        deaths: vec![PullDeath {
            entity_id: 7,
            name: "Vexa".into(),
            secs: 100.5,
            killer: 0,
        }],
        raid_size: 1,
        end_reason: PullEnd::Kill,
        ..Default::default()
    };
    let written = serde_json::to_value(PullRecord::from(&fight)).unwrap();
    let mut expected: serde_json::Value = serde_json::from_str(
        r#"{
        "encounter_id": 3,
        "start_time": "2026-12-18T20:00:00",
        "end_time": "2026-12-18T20:06:30",
        "duration_secs": 389,
        "kind": "Raid",
        "area_name": "Dread Palace",
        "area_id": 5,
        "server": "he3000",
        "difficulty": "8 Player Master",
        "boss_name": "Dread Master Bestia",
        "display_name": "Bestia - 1",
        "success": true,
        "end_reason": "kill",
        "partial": false,
        "raid_size": 1,
        "progress": {
            "bosses": [{
                "name": "Dread Master Bestia", "npc_id": 11, "lowest_pct": 0.0, "lowest_at_secs": 389.5,
                "last_pct": 0.0, "dead": true
            }],
            "phase_reached": {"id": "p2", "name": "Burn", "index": 1},
            "phases_seen": [["p1", 0.0], ["p2", 200.5]]
        },
        "deaths": [{"entity_id": 7, "name": "Vexa", "secs": 100.5}],
        "roster": [{
            "entity_id": 7, "name": "Vexa", "discipline": "Darkness", "discipline_name": "Darkness",
            "item_rating": 350, "dps": 1000, "edps": 0, "bossdps": 0, "hps": 0, "ehps": 0, "dtps": 0, "apm": 0.0,
            "crit_pct": 25.5, "crit_damage_pct": 0.0,
            "totals": {
                "damage": 389500, "healing": 0, "healing_raw": 0, "taken": 0, "received": 0, "received_raw": 0,
                "shielding": 0
            }
        }],
        "challenges": [{
            "name": "Burn", "metric": "DamageTaken", "total_value": 1000, "per_second": 100.0,
            "by_player": [[7, 1000]], "duration_secs": 10.0, "personal_best": false
        }],
        "is_warzone": false
    }"#,
    )
    .unwrap();
    expected["start_ms"] = json!(super::super::start_ms_of("2026-12-18T20:00:00").unwrap());
    assert_eq!(written, expected);

    let file = json!({
        "version": HISTORY_VERSION,
        "filename": "combat_2026-12-18_19_00_00_000000.txt",
        "character_name": null,
        "started_at": null,
        "pulls": [expected]
    });
    let read = load(&file).history;
    assert_eq!(serde_json::to_value(&read.pulls[0]).unwrap(), written);
}
