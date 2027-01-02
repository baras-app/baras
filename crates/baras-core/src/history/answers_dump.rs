//! What the History tab and the roster answer over the player's own history, as JSON: to compare a change of the rules
//! behind it with the code before. Reads the config folder and writes nothing but the file named:
//! `BARAS_ANSWERS=<file> cargo test --release -p baras-core dump_answers -- --ignored`

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use baras_engine::facts::AreaCatalog;
use baras_types::characters::{ManualLock, character_key};
use baras_types::history::{PullFilter, PullRow};
use baras_types::{Tier, difficulty_parts, short_difficulty};

use super::{LibraryMeta, PullIndex};
use crate::characters::{CharacterStore, lockouts, to_utc_ms};
use crate::library::content_tags;
use crate::log_folder::FileAreaEntry;

fn everything() -> PullFilter {
    PullFilter {
        flashpoints: true,
        show_hidden: true,
        ..Default::default()
    }
}

fn runs(index: &PullIndex, catalog: &AreaCatalog, meta: &LibraryMeta) -> Value {
    index
        .runs(catalog, &everything(), meta)
        .into_iter()
        .map(|run| {
            let detail = index.run_detail(&run.filename, run.start_ms, catalog, meta);
            json!({ "summary": run, "detail": detail })
        })
        .collect()
}

fn filtered(index: &PullIndex, catalog: &AreaCatalog, meta: &LibraryMeta) -> Value {
    let mut out = Vec::new();
    for tier in ["", "Story", "Veteran", "Master"] {
        for group_size in ["", "8", "16"] {
            let filter = PullFilter {
                tier: tier.into(),
                group_size: group_size.into(),
                ..everything()
            };
            let cleared = index.runs(catalog, &filter, meta).iter().filter(|r| r.cleared).count();
            out.push(json!({
                "tier": tier,
                "size": group_size,
                "runs": index.runs(catalog, &filter, meta).len(),
                "cleared": cleared,
                "overview": index.overview(&filter, catalog, meta),
            }));
        }
    }
    out.into()
}

fn matches(index: &PullIndex) -> Value {
    let mut matches = index.pvp_matches();
    matches.sort_by(|a, b| (&a.filename, a.start_ms).cmp(&(&b.filename, b.start_ms)));
    json!(matches)
}

fn identities(index: &PullIndex) -> Value {
    let logs: BTreeMap<&str, Value> = index
        .logs()
        .map(|l| {
            let answers = json!({
                "character": l.character,
                "server": l.server,
                "started_ms": l.started_ms,
                "rating": l.rating,
                "pulls": l.rows,
            });
            (l.filename, answers)
        })
        .collect();
    let renames: Vec<[&str; 4]> = index
        .renames()
        .iter()
        .map(|r| [&r.old_name, &r.old_server, &r.new_name, &r.new_server].map(String::as_str))
        .collect();
    json!({ "logs": logs, "renames": renames, "name_changes": index.name_changes() })
}

/// Of each character after each day it killed an operation boss
fn lockouts_over_time(index: &PullIndex, catalog: &AreaCatalog) -> Value {
    let store = CharacterStore::load();
    let mut characters: BTreeMap<String, Vec<&PullRow>> = BTreeMap::new();
    for log in index.logs() {
        characters
            .entry(character_key(log.character, log.server))
            .or_default()
            .extend(log.rows);
    }
    let mut out = BTreeMap::new();
    for (key, mut rows) in characters {
        rows.sort_by(|a, b| (a.start_ms, &a.filename).cmp(&(b.start_ms, &b.filename)));
        let last_kills: BTreeMap<&str, i64> = rows
            .iter()
            .filter(|r| r.is_operation && r.success)
            .filter_map(|r| Some((r.timestamp.get(..10)?, r.start_ms + r.duration_seconds * 1000)))
            .collect();
        let days: BTreeMap<&str, Value> = last_kills
            .into_iter()
            .map(|(day, killed)| {
                let now = to_utc_ms(killed);
                let until: Vec<&PullRow> = rows.iter().copied().filter(|r| r.start_ms <= killed).collect();
                let manual: Vec<ManualLock> = store
                    .characters
                    .get(&key)
                    .into_iter()
                    .flat_map(|r| r.manual_locks.iter().filter(|m| m.marked_ms <= now).cloned())
                    .collect();
                let mut locked = lockouts(&until, &manual, catalog, store.reset_hour_utc, now);
                locked.sort_by(|a, b| (&a.operation, &a.tier).cmp(&(&b.operation, &b.tier)));
                (day, json!(locked))
            })
            .collect();
        out.insert(key, json!(days));
    }
    json!(out)
}

fn areas(index: &PullIndex) -> Value {
    let mut out = BTreeMap::new();
    for log in index.logs() {
        let stem = log.filename.strip_suffix(".json").unwrap_or(log.filename);
        for a in index.facts_for(stem).map_or(&[][..], |f| f.areas) {
            let entry = FileAreaEntry {
                area_id: a.area_id,
                area_name: a.area_name.clone(),
                difficulty_id: a.difficulty_id,
                difficulty_name: a.difficulty.clone(),
            };
            let key = format!("{} {} {} {}", a.area_id, a.area_name, a.difficulty_id, a.difficulty);
            let answers = json!({
                "shown": entry.display_name(),
                "tier": entry.difficulty_tier(),
                "tags": content_tags(&[entry], &[]),
            });
            out.insert(key, answers);
        }
    }
    json!(out)
}

fn difficulties(index: &PullIndex) -> Value {
    let logged: BTreeSet<&str> = index
        .logs()
        .flat_map(|l| l.rows.iter().map(|r| r.difficulty.as_str()))
        .collect();
    logged
        .into_iter()
        .map(|d| {
            let (tier, size) = difficulty_parts(d);
            json!([d, (tier.map_or("", Tier::name), size), short_difficulty(d)])
        })
        .collect()
}

fn definitions(index: &PullIndex, catalog: &AreaCatalog) -> Value {
    let ids: BTreeSet<i64> = index
        .logs()
        .flat_map(|l| l.rows.iter().map(|r| r.area_id))
        .chain(catalog.timed_areas().map(|(id, _)| id))
        .collect();
    let mut out = BTreeMap::new();
    for (id, area) in ids.into_iter().filter_map(|id| Some((id, catalog.area(id)?))) {
        let mut modes = BTreeMap::new();
        for key in ["", "story", "veteran", "master"] {
            let tier = Tier::from_name(key);
            for size in [0, 4, 8, 16] {
                let bosses: Vec<&str> = area.bosses_at(tier, size).map(|b| b.name.as_str()).collect();
                let limit = area.timer_at(tier, size).map(|t| t.limit_secs);
                modes.insert(format!("{key} {size}"), json!({ "bosses": bosses, "limit": limit }));
            }
        }
        let tiers: Vec<&str> = area.tiers().into_iter().map(Tier::key).collect();
        out.insert(id, json!({ "name": area.name, "tiers": tiers, "modes": modes }));
    }
    json!(out)
}

#[test]
#[ignore = "reads the player's own history, see above"]
fn dump_answers() {
    let to = PathBuf::from(std::env::var_os("BARAS_ANSWERS").expect("BARAS_ANSWERS names the file to write"));
    let config = crate::paths::config_dir().expect("a config folder");
    assert!(!to.starts_with(&config), "the config folder is only read");

    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/encounters");
    let catalog = AreaCatalog::load(Some(&bundled), crate::paths::user_encounters_dir().as_deref());
    let meta = LibraryMeta::load();
    let mut index = PullIndex::default();
    index.refresh(Path::new(".")).unwrap();

    let answers = json!({
        "runs": runs(&index, &catalog, &meta),
        "run_keys": index.run_keys(&catalog, &meta),
        "filtered": filtered(&index, &catalog, &meta),
        "matches": matches(&index),
        "dummies": index.dummy_parses().len(),
        "identities": identities(&index),
        "lockouts": lockouts_over_time(&index, &catalog),
        "areas": areas(&index),
        "difficulties": difficulties(&index),
        "definitions": definitions(&index, &catalog),
    });
    std::fs::write(&to, serde_json::to_vec_pretty(&answers).unwrap()).unwrap();
}
