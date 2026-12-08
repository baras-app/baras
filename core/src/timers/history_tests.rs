use super::history::{TimerHistory, stable_hash, structural_hash};
use crate::dsl::BossTimerDefinition;

fn timer(extra: &str) -> BossTimerDefinition {
    toml::from_str(&format!(
        "id = \"t\"\nname = \"T\"\nduration_secs = 10.0\ntrigger = {{ type = \"combat_start\" }}\n{extra}"
    ))
    .unwrap()
}

#[test]
fn hash_is_stable() {
    // FNV-1a 64 of `{"a":1}`: must never change, shipped indexes depend on it
    assert_eq!(stable_hash(&serde_json::json!({"a": 1})), 11258580006047770801);
}

#[test]
fn structure_ignores_cosmetic_fields() {
    let a = timer("color = [255, 0, 0, 255]\nshow_at_secs = 20.0\nenabled = false");
    let b = timer("color = [0, 0, 255, 255]\naudio = { enabled = true, file = \"x.mp3\" }");
    assert_eq!(structural_hash(&a), structural_hash(&b));
    let c = timer("color = [255, 0, 0, 255]\nwindow_gcds = 1.0");
    assert_ne!(structural_hash(&a), structural_hash(&c));
}

#[test]
fn older_version_counts_as_shipped() {
    let v1 = timer("");
    let mut v2 = timer("");
    v2.duration_secs = 12.0;
    let mut history = TimerHistory::default();
    history.add("boss", &v1);
    history.add("boss", &v2);
    assert!(history.is_shipped_structure("boss", &v1));
    assert!(history.is_shipped_structure("boss", &v2));
    let mut mine = v1.clone();
    mine.duration_secs = 99.0;
    assert!(!history.is_shipped_structure("boss", &mine));
    assert!(!history.is_shipped_structure("other_boss", &v1));
}

#[test]
fn shipped_cosmetic_value_matches() {
    let mut history = TimerHistory::default();
    history.add("boss", &timer("color = [255, 0, 0, 255]\naudio = { file = \"a.mp3\" }"));
    history.add("boss", &timer("color = [0, 255, 0, 255]"));
    let shipped = |field, value: serde_json::Value| history.is_shipped_value("boss", "t", field, &value);
    assert!(shipped("color", serde_json::json!([255, 0, 0, 255])));
    assert!(shipped("color", serde_json::json!([0, 255, 0, 255])));
    assert!(!shipped("color", serde_json::json!([1, 2, 3, 255])));
    assert!(shipped("audio_file", serde_json::json!("a.mp3")));
    assert!(shipped("audio_file", serde_json::Value::Null), "v2 shipped no sound");
    assert!(!shipped("audio_file", serde_json::json!("mine.mp3")));
}

#[test]
fn round_trips_through_json() {
    let mut history = TimerHistory::default();
    history.add("boss", &timer(""));
    let back: TimerHistory = serde_json::from_str(&serde_json::to_string(&history).unwrap()).unwrap();
    assert!(back.is_shipped_structure("boss", &timer("")));
}

#[test]
fn shipped_enabled_matches() {
    let mut history = TimerHistory::default();
    history.add("boss", &timer("enabled = false"));
    let shipped = |field, value: serde_json::Value| history.is_shipped_value("boss", "t", field, &value);
    assert!(shipped("enabled", serde_json::json!(false)));
    assert!(!shipped("enabled", serde_json::json!(true)));
    assert!(shipped("audio_enabled", serde_json::json!(false)));
}

#[test]
fn structure_ignores_display_text_alert_on_and_audio_offset() {
    let a = timer("display_text = \"Short\"\nalert_on = \"on_expire\"\naudio = { offset = 3 }");
    assert_eq!(structural_hash(&a), structural_hash(&timer("")));
    assert_eq!(structural_hash(&timer("note = \"x\"")), structural_hash(&timer("")));
    let mut history = TimerHistory::default();
    history.add("boss", &a);
    assert!(history.is_shipped_value("boss", "t", "display_text", &serde_json::json!("Short")));
    assert!(history.is_shipped_value("boss", "t", "alert_on", &serde_json::json!("on_expire")));
    assert!(history.is_shipped_value("boss", "t", "audio_offset", &serde_json::json!(3)));
}
