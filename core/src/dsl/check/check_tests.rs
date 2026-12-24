use std::path::{Path, PathBuf};

use super::*;

fn codes(report: &CheckReport) -> Vec<(Option<usize>, &'static str)> {
    report.problems.iter().map(|p| (p.line, p.code)).collect()
}

/// The legacy copies are frozen with the mistakes they had
#[test]
fn shipped_definitions_have_no_errors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../definitions");
    let report = check_path(&root, Some(&root)).unwrap();
    let errors: Vec<String> = report
        .problems
        .iter()
        .filter(|p| p.level == Level::Error && !p.file.to_string_lossy().contains(".legacy."))
        .map(Problem::to_string)
        .collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[cfg(feature = "schema")]
#[test]
fn schemas_know_the_other_names_of_a_field() {
    let schema = encounter_schema();
    let phase = &schema["$defs"]["PhaseDefinition"];
    assert_eq!(phase["properties"]["trigger"]["deprecated"], true);
    assert_eq!(phase["additionalProperties"], false);
    assert_eq!(
        effect_schema()["$defs"]["EffectDefinition"]["additionalProperties"],
        false
    );
}

#[test]
fn an_overlay_is_checked_against_its_bundled_file() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, content: &str| -> PathBuf {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content).unwrap();
        path
    };
    write(
        "bundled/operations/op.toml",
        r#"
[area]
name = "Op"
area_id = 7

[[boss]]
id = "rev"
name = "Rev"

[[boss.phase]]
id = "p1"
name = "P1"
start_trigger = { type = "combat_start" }
"#,
    );
    let overlay = write(
        "op_custom.toml",
        r#"[[boss]]
id = "rev"
difficulties = ["veteran"]

[[boss.timer]]
id = "mine"
name = "Mine"
duration = 30
trigger = { type = "damage_dealt", abilities = [1] }
conditions = [
  { type = "phase_active", phase_ids = ["p1"] },
  { type = "phase_active", phase_ids = ["p2"] },
]
"#,
    );
    let report = check_path(&overlay, Some(&dir.path().join("bundled"))).unwrap();
    assert_eq!(
        codes(&report),
        [
            (Some(3), "ignored-field"),
            (Some(8), "unknown-field"),
            (Some(9), "never-fires"),
            (Some(12), "unknown-reference"),
        ]
    );
    assert!(
        report.notes[0].ends_with("merged into rev: +1 timer"),
        "{:?}",
        report.notes
    );
}
