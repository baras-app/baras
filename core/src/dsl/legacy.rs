//! Bosses as they were before dynamic boss timers, for players who turn them off.
//!
//! A bundled `<stem>.legacy.toml` holds the old version of each reworked boss. The user's edits to
//! those bosses made before the rework live in `<stem>.legacy_custom.toml`, moved there once from
//! `<stem>_custom.toml` so they never land on the new timers

use std::fs;
use std::path::{Path, PathBuf};

use super::BossEncounterDefinition;
use super::loader::{find_custom_file, load_bosses_from_file};

/// Beside a bundled file: the old bosses
pub(super) const LEGACY_SUFFIX: &str = ".legacy.toml";
/// Beside a custom file: the user's edits to the old bosses
pub(super) const LEGACY_CUSTOM_SUFFIX: &str = ".legacy_custom.toml";
/// In the user's encounters dir once the edits were moved
pub const MIGRATED_MARKER: &str = ".dynamic-timers-migrated";
const BACKUP_SUFFIX: &str = ".pre-dynamic-timers.bak";

pub(super) fn legacy_path(file_path: &Path) -> Option<PathBuf> {
    let stem = file_path.file_stem()?.to_str()?;
    Some(file_path.with_file_name(format!("{stem}{LEGACY_SUFFIX}"))).filter(|p| p.exists())
}

/// Replace bosses with their legacy version by id; returns the ids replaced
pub(super) fn replace_with_legacy(bosses: &mut [BossEncounterDefinition], file_path: &Path) -> Vec<String> {
    let Some(legacy_path) = legacy_path(file_path) else {
        return Vec::new();
    };
    let legacy = match load_bosses_from_file(&legacy_path) {
        Ok(legacy) => legacy,
        Err(e) => {
            tracing::warn!(path = %legacy_path.display(), error = %e, "Failed to load legacy boss file");
            return Vec::new();
        }
    };
    let mut replaced = Vec::new();
    for old in legacy {
        if let Some(boss) = bosses.iter_mut().find(|b| b.id == old.id) {
            // the legacy file has no [area] header: the area stays the bundled boss's,
            // as does the death-attribution flag (not timer data; legacy files are frozen)
            let area = (
                std::mem::take(&mut boss.area_name),
                boss.area_id,
                boss.area_type,
                boss.model_path.take(),
                boss.unexplained_deaths_are_stuck,
            );
            *boss = old;
            (
                boss.area_name,
                boss.area_id,
                boss.area_type,
                boss.model_path,
                boss.unexplained_deaths_are_stuck,
            ) = area;
            boss.build_indexes();
            replaced.push(boss.id.clone());
        }
    }
    replaced
}

/// Where an editor save for `boss_id` goes while dynamic timers are off: the legacy custom file
/// beside `custom_path` when the bundled file has a legacy version of the boss, else `custom_path`
pub fn opted_out_edit_target(bundled_file: &Path, custom_path: PathBuf, boss_id: &str) -> PathBuf {
    let has_legacy = legacy_path(bundled_file)
        .and_then(|p| load_bosses_from_file(&p).ok())
        .is_some_and(|bosses| bosses.iter().any(|b| b.id == boss_id));
    let name = custom_path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    match has_legacy && name.ends_with("_custom.toml") {
        true => custom_path.with_file_name(name.replace("_custom.toml", LEGACY_CUSTOM_SUFFIX)),
        false => custom_path,
    }
}

/// Bosses reworked in the first release with dynamic timers: its marker file was written empty
const FIRST_REWORKED: [&str; 2] = ["revan", "corruptor_zero"];

/// Once per reworked boss: move the user's edits to it from `<stem>_custom.toml` into
/// `<stem>.legacy_custom.toml`, after backing the custom file up. Returns the files changed. A
/// custom file that cannot be read is left untouched. The marker lists the bosses done; each is
/// marked even with nothing to move, so edits made to the new boss afterwards are never moved
pub fn migrate_legacy_customs(bundled_dir: &Path, user_dir: &Path) -> Result<usize, String> {
    let marker = user_dir.join(MIGRATED_MARKER);
    let mut done: Vec<String> = match fs::read_to_string(&marker) {
        Ok(listed) if listed.trim().is_empty() => FIRST_REWORKED.map(String::from).to_vec(),
        Ok(listed) => listed.lines().map(String::from).collect(),
        Err(_) => Vec::new(),
    };
    let known = done.len();
    let mut legacy_files = Vec::new();
    collect_legacy_files(bundled_dir, &mut legacy_files);
    let mut changed = 0;
    for legacy in legacy_files {
        let ids: Vec<String> = match load_bosses_from_file(&legacy) {
            Ok(bosses) => bosses
                .into_iter()
                .map(|b| b.id)
                .filter(|id| !done.contains(id))
                .collect(),
            Err(e) => {
                tracing::warn!(error = %e, "Skipping unreadable legacy boss file");
                continue;
            }
        };
        if ids.is_empty() {
            continue;
        }
        let name = legacy.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let bundled = legacy.with_file_name(name.replace(LEGACY_SUFFIX, ".toml"));
        if let Some(custom) = find_custom_file(&bundled, user_dir) {
            match move_legacy_edits(&custom, &ids) {
                Ok(moved) => changed += usize::from(moved),
                Err(e) => tracing::warn!(error = %e, "Left a custom file it could not read as it is"),
            }
        }
        done.extend(ids);
    }
    if done.len() != known || !marker.exists() {
        crate::atomic_write::write_atomic(&marker, done.join("\n").as_bytes())
            .map_err(|e| format!("Failed to write {}: {e}", marker.display()))?;
    }
    Ok(changed)
}

fn collect_legacy_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for path in fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        if path.is_dir() {
            collect_legacy_files(&path, out);
        } else if path.to_str().is_some_and(|p| p.ends_with(LEGACY_SUFFIX)) {
            out.push(path);
        }
    }
}

/// Split one custom file. Edited as raw TOML so every field the user wrote is kept as written
fn move_legacy_edits(custom: &Path, ids: &[String]) -> Result<bool, String> {
    let io = |e: std::io::Error| format!("{}: {e}", custom.display());
    let content = fs::read_to_string(custom).map_err(io)?;
    let mut table: toml::Table = toml::from_str(&content).map_err(|e| format!("{}: {e}", custom.display()))?;
    let Some(toml::Value::Array(bosses)) = table.remove("boss") else {
        return Ok(false);
    };
    let is_legacy = |b: &toml::Value| {
        b.get("id")
            .and_then(|v| v.as_str())
            .is_some_and(|id| ids.iter().any(|i| i == id))
    };
    let (moved, kept): (Vec<_>, Vec<_>) = bosses.into_iter().partition(is_legacy);
    if moved.is_empty() {
        return Ok(false);
    }

    let file_name = custom.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let backup = custom.with_file_name(format!("{file_name}{BACKUP_SUFFIX}"));
    if !backup.exists() {
        crate::atomic_write::write_atomic(&backup, content.as_bytes()).map_err(io)?;
    }
    let legacy_custom = custom.with_file_name(file_name.replace("_custom.toml", LEGACY_CUSTOM_SUFFIX));
    let mut old: toml::Table = match fs::read_to_string(&legacy_custom) {
        Ok(content) => toml::from_str(&content).map_err(|e| format!("{}: {e}", legacy_custom.display()))?,
        Err(_) => toml::Table::new(),
    };
    let mut merged = match old.remove("boss") {
        Some(toml::Value::Array(bosses)) => bosses,
        _ => Vec::new(),
    };
    for boss in moved {
        merge_value(&mut merged, boss);
    }
    old.insert("boss".into(), toml::Value::Array(merged));
    write_toml(&legacy_custom, &old)?;
    if !kept.is_empty() {
        table.insert("boss".into(), toml::Value::Array(kept));
    }
    write_toml(custom, &table)?;
    Ok(true)
}

/// Add a table to a list, merging into the entry with the same `id` (or `name`, for entities):
/// keys it sets win, lists of tables merge the same way
fn merge_value(list: &mut Vec<toml::Value>, item: toml::Value) {
    let key = |v: &toml::Value| {
        v.get("id")
            .or_else(|| v.get("name"))
            .and_then(|k| k.as_str())
            .map(String::from)
    };
    let Some(existing) = key(&item).and_then(|k| list.iter_mut().find(|v| key(v).as_deref() == Some(&k))) else {
        list.push(item);
        return;
    };
    let (Some(existing), toml::Value::Table(item)) = (existing.as_table_mut(), item) else {
        return;
    };
    for (field, value) in item {
        match (existing.get_mut(&field), value) {
            (Some(toml::Value::Array(have)), toml::Value::Array(new)) if new.iter().all(|v| v.is_table()) => {
                for v in new {
                    merge_value(have, v);
                }
            }
            (_, value) => {
                existing.insert(field, value);
            }
        }
    }
}

fn write_toml(path: &Path, table: &toml::Table) -> Result<(), String> {
    let content = toml::to_string(table).map_err(|e| format!("{}: {e}", path.display()))?;
    crate::atomic_write::write_atomic(path, content.as_bytes())
        .map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

#[cfg(test)]
#[path = "legacy_tests.rs"]
mod tests;
