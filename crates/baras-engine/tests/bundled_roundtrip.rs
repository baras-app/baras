//! Bundled encounter files must survive load -> save unchanged in shape.
//!
//! `BARAS_ROUNDTRIP_OUT=<file> cargo test -p baras-engine --test bundled_roundtrip -- --ignored`
//! writes one re-serialized dump of every bundled encounter file. Run it before and after a
//! change to the definition types and diff the two files.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use baras_engine::dsl::BossConfig;

fn toml_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read definitions dir").flatten() {
        let path = entry.path();
        if path.is_dir() {
            toml_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "toml") {
            out.push(path);
        }
    }
}

fn dump() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/encounters");
    let mut files = Vec::new();
    toml_files(&root, &mut files);
    files.sort();
    assert!(!files.is_empty());

    let mut out = String::new();
    for path in files {
        let text = std::fs::read_to_string(&path).expect("read definition");
        let config: BossConfig =
            toml::from_str(&text).unwrap_or_else(|e| panic!("{} failed to parse: {e}", path.display()));
        let again = toml::to_string(&config).expect("serialize definition");
        let reparsed: BossConfig = toml::from_str(&again).expect("re-parse serialized definition");
        assert_eq!(
            again,
            toml::to_string(&reparsed).expect("serialize again"),
            "{} is not stable across a second round trip",
            path.display()
        );
        let _ = writeln!(out, "# ═══ {}\n{again}", path.strip_prefix(&root).unwrap().display());
    }
    out
}

#[test]
fn bundled_definitions_round_trip() {
    dump();
}

#[test]
#[ignore = "writes a dump for before/after comparison"]
fn write_round_trip_dump() {
    let target = std::env::var("BARAS_ROUNDTRIP_OUT").expect("set BARAS_ROUNDTRIP_OUT");
    std::fs::write(target, dump()).expect("write dump");
}
