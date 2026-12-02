use baras_types::history::BestOccurrence;

use super::record::ChallengeLine;

const OWNER: i64 = 7;

#[test]
fn old_challenge_line_loads() {
    // A v12 line: no duration or occurrences
    let line: ChallengeLine = serde_json::from_str(
        r#"{"name":"Burn","metric":"Damage","total_value":1000,"per_second":10.0,"by_player":[[7,400],[8,600]]}"#,
    )
    .unwrap();
    let c = line.for_owner(OWNER).unwrap();
    assert_eq!(c.value, 400);
    assert_eq!(c.per_second, Some(4.0));
    assert_eq!(c.best_single, None);
}

#[test]
fn owner_without_value_is_skipped() {
    let line: ChallengeLine =
        serde_json::from_str(r#"{"name":"Burn","metric":"Damage","total_value":600,"by_player":[[8,600]]}"#).unwrap();
    assert!(line.for_owner(OWNER).is_none());
}

#[test]
fn best_single_picks_owner_peak() {
    let line: ChallengeLine = serde_json::from_str(
        r#"{"name":"Volt","metric":"Damage","total_value":900,"duration_secs":30.0,"by_player":[[7,600],[8,300]],
            "occurrences":[
              {"duration_secs":10.0,"total_value":200,"by_player":[[7,100],[8,100]]},
              {"duration_secs":10.0,"total_value":400,"by_player":[[7,300],[8,100]]},
              {"duration_secs":10.0,"total_value":300,"by_player":[[7,200],[8,100]]}]}"#,
    )
    .unwrap();
    let c = line.for_owner(OWNER).unwrap();
    assert_eq!(c.per_second, Some(20.0));
    assert_eq!(
        c.best_single,
        Some(BestOccurrence {
            number: 2,
            value: 300,
            per_second: Some(30.0)
        })
    );
}

#[test]
fn count_challenge_ranks_by_raw_count() {
    let line: ChallengeLine = serde_json::from_str(
        r#"{"name":"Kicks","metric":"InterruptCount","total_value":8,"per_second":0.1,"duration_secs":80.0,"by_player":[[7,8]],
            "occurrences":[{"duration_secs":10.0,"total_value":3,"by_player":[[7,3]]},
                           {"duration_secs":40.0,"total_value":5,"by_player":[[7,5]]}]}"#,
    )
    .unwrap();
    let c = line.for_owner(OWNER).unwrap();
    assert_eq!(c.per_second, None);
    assert_eq!(
        c.best_single,
        Some(BestOccurrence {
            number: 2,
            value: 5,
            per_second: None
        })
    );
}

#[test]
fn excluded_challenge_has_no_owner_value() {
    let line: ChallengeLine = serde_json::from_str(
        r#"{"name":"Shield DPS","metric":"Damage","total_value":500,"per_second":5.0,"by_player":[[7,500]],"personal_best":false}"#,
    )
    .unwrap();
    assert!(line.for_owner(OWNER).is_none());
}
