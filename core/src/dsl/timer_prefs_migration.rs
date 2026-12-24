//! One-time move of cosmetic edits in custom timer copies into timer preferences.
//! Before preferences held cosmetic fields, changing a bundled timer's color or sound saved a full
//! copy of the timer in `<stem>_custom.toml`, which pinned it: later fixes to the timer never
//! reached the player. This splits each copy against the bundled timer and every shipped version of
//! it ([`TimerHistory`]): the player's own cosmetic values become preferences, and a copy whose
//! structure is some shipped version is removed. Copies with a structural edit stay as written.
//! Each changed file is backed up first, custom files are edited as raw TOML, and the marker is written
//! last so an interrupted run starts over.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::BossTimerDefinition;
use super::legacy::{LEGACY_CUSTOM_SUFFIX, LEGACY_SUFFIX, legacy_path};
use super::loader::{find_custom_file, find_user_file, load_bosses_from_file};
use super::version::refuse_newer;
use crate::timers::history::{TimerHistory, preference_values, structural_hash};
use crate::timers::{TimerPreference, TimerPreferences, boss_timer_key};

pub const MARKER: &str = ".timer-prefs-migrated";
const BACKUP_SUFFIX: &str = ".pre-timer-prefs.bak";

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct TimerMigrationReport {
    pub prefs_set: usize,
    pub copies_removed: usize,
    pub pinned: Vec<(String, String, String)>,
    pub skipped_files: Vec<String>,
}

impl TimerMigrationReport {
    pub fn is_empty(&self) -> bool {
        self.prefs_set == 0 && self.copies_removed == 0 && self.pinned.is_empty() && self.skipped_files.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Split {
    pub prefs: TimerPreference,
    pub keep_copy: bool,
}

/// A value becomes a preference only when it differs from `base` and no version shipped it; the copy
/// stays only when its structure differs from `base` and every shipped version. `base` None = player-added.
pub fn split_timer(
    boss_id: &str,
    custom: &BossTimerDefinition,
    base: Option<&BossTimerDefinition>,
    history: &TimerHistory,
) -> Split {
    let Some(base) = base else {
        return Split {
            prefs: TimerPreference::default(),
            keep_copy: true,
        };
    };
    let mut prefs = TimerPreference::from_diff(base, custom);
    if custom.enabled != base.enabled {
        prefs.enabled = Some(custom.enabled);
    }
    if custom.audio.enabled != base.audio.enabled {
        prefs.audio_enabled = Some(custom.audio.enabled);
    }
    for (field, value) in preference_values(custom) {
        if history.is_shipped_value(boss_id, &custom.id, field, &value) {
            prefs.clear_field(field);
        }
    }
    // roles on a copy have no preference form here: keep the copy rather than drop them
    let keep_copy = custom.roles != base.roles
        || (structural_hash(custom) != structural_hash(base) && !history.is_shipped_structure(boss_id, custom));
    Split { prefs, keep_copy }
}

// ═══════════════════════════════════════════════════════════════════════════
// Migration
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Default)]
struct FileSplit {
    prefs: Vec<(String, TimerPreference)>,
    rewritten: Option<toml::Table>,
    removed: usize,
    pinned: Vec<(String, String, String)>,
}

/// With `dry_run` nothing is written. An unreadable preferences file aborts before anything is written.
pub fn migrate_timer_preferences(
    bundled_dir: &Path,
    user_dir: &Path,
    prefs_path: &Path,
    history: &TimerHistory,
    dry_run: bool,
) -> Result<TimerMigrationReport, String> {
    let marker = user_dir.join(MARKER);
    let mut report = TimerMigrationReport::default();
    if marker.exists() {
        return Ok(report);
    }
    let original = match prefs_path.exists() {
        true => TimerPreferences::load(prefs_path).map_err(|e| e.to_string())?,
        false => TimerPreferences::new(),
    };

    let mut bundled_files = Vec::new();
    collect_bundled(bundled_dir, &mut bundled_files);
    let (mut from_custom, mut from_legacy, mut edits) = (Vec::new(), Vec::new(), Vec::new());
    for bundled in &bundled_files {
        let bosses = match load_bosses_from_file(bundled) {
            Ok(bosses) => bosses,
            Err(e) => {
                tracing::warn!(error = %e, "Timer preference migration skipped a bundled file");
                continue;
            }
        };
        let legacy = legacy_path(bundled)
            .and_then(|p| load_bosses_from_file(&p).ok())
            .unwrap_or_default();
        let files = [
            (find_custom_file(bundled, user_dir), false),
            (find_user_file(bundled, user_dir, LEGACY_CUSTOM_SUFFIX), true),
        ];
        for (path, is_legacy) in files {
            let Some(path) = path else { continue };
            let name = file_name(&path);
            let base_bosses = if is_legacy { &legacy } else { &bosses };
            match split_file(&path, &bosses, base_bosses, history) {
                Ok((text, split)) => {
                    // legacy copies apply only with dynamic timers off: never removed, never pinned here
                    if is_legacy {
                        from_legacy.extend(split.prefs);
                    } else {
                        report.copies_removed += split.removed;
                        report
                            .pinned
                            .extend(split.pinned.into_iter().map(|(_, b, t)| (name.clone(), b, t)));
                        from_custom.extend(split.prefs);
                        if let Some(table) = split.rewritten {
                            edits.push((path, text, table));
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Timer preference migration left a custom file as it is");
                    report.skipped_files.push(name);
                }
            }
        }
    }

    // a preference already set wins, then `_custom.toml`, then `.legacy_custom.toml`
    let mut prefs = original.clone();
    for (key, found) in from_custom.iter().chain(&from_legacy) {
        let mut pref = prefs.get(key).cloned().unwrap_or_default();
        pref.fill_unset(found);
        prefs.set(key.clone(), pref);
    }
    let mut changed_keys: Vec<&String> = from_custom
        .iter()
        .chain(&from_legacy)
        .map(|(k, _)| k)
        .filter(|k| prefs.get(k) != original.get(k))
        .collect();
    changed_keys.sort();
    changed_keys.dedup();
    report.prefs_set = changed_keys.len();
    if dry_run {
        return Ok(report);
    }

    // backups, then preferences, then custom files, then the marker
    let prefs_changed = report.prefs_set > 0;
    if prefs_changed && prefs_path.exists() {
        let text = fs::read(prefs_path).map_err(|e| format!("{}: {e}", prefs_path.display()))?;
        backup(prefs_path, &text)?;
    }
    for (path, text, _) in &edits {
        backup(path, text.as_bytes())?;
    }
    if prefs_changed {
        prefs.save(prefs_path).map_err(|e| e.to_string())?;
    }
    for (path, _, table) in &edits {
        let content = toml::to_string(table).map_err(|e| format!("{}: {e}", path.display()))?;
        crate::atomic_write::write_atomic(path, content.as_bytes())
            .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    }
    crate::atomic_write::write_atomic(&marker, b"")
        .map_err(|e| format!("Failed to write {}: {e}", marker.display()))?;
    Ok(report)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string()
}

fn backup(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let backup = path.with_file_name(format!("{}{BACKUP_SUFFIX}", file_name(path)));
    if backup.exists() {
        return Ok(());
    }
    crate::atomic_write::write_atomic(&backup, bytes).map_err(|e| format!("Failed to write {}: {e}", backup.display()))
}

fn collect_bundled(dir: &Path, out: &mut Vec<PathBuf>) {
    for path in fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        if path.is_dir() {
            collect_bundled(&path, out);
        } else if path.extension().is_some_and(|e| e == "toml") && !file_name(&path).ends_with(LEGACY_SUFFIX) {
            out.push(path);
        }
    }
}

/// `bosses` gives the preference keys (area and boss names), `base_bosses` the timers compared with.
fn split_file(
    path: &Path,
    bosses: &[super::BossEncounterDefinition],
    base_bosses: &[super::BossEncounterDefinition],
    history: &TimerHistory,
) -> Result<(String, FileSplit), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    refuse_newer(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut table: toml::Table = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut split = FileSplit::default();
    let Some(toml::Value::Array(entries)) = table.get_mut("boss") else {
        return Ok((text, split));
    };
    for entry in entries.iter_mut() {
        let Some(boss_id) = entry.get("id").and_then(|v| v.as_str()).map(String::from) else {
            continue;
        };
        let Some(boss) = bosses.iter().find(|b| b.id == boss_id) else {
            continue;
        };
        let base = base_bosses.iter().find(|b| b.id == boss_id).unwrap_or(boss);
        let Some(toml::Value::Array(timers)) = entry.get_mut("timer") else {
            continue;
        };
        timers.retain(|raw| {
            let Some(base) = raw
                .get("id")
                .and_then(|v| v.as_str())
                .and_then(|id| base.timers.iter().find(|t| t.id == id))
            else {
                return true; // the player's own timer
            };
            let Ok(custom) = raw.clone().try_into::<BossTimerDefinition>() else {
                return true;
            };
            let s = split_timer(&boss_id, &custom, Some(base), history);
            if !s.prefs.is_empty() {
                split
                    .prefs
                    .push((boss_timer_key(&boss.area_name, &boss.name, &custom.id), s.prefs));
            }
            if s.keep_copy {
                split.pinned.push((String::new(), boss_id.clone(), custom.id));
            } else {
                split.removed += 1;
            }
            s.keep_copy
        });
        if timers.is_empty()
            && let Some(t) = entry.as_table_mut()
        {
            t.remove("timer");
        }
    }
    if split.removed > 0 {
        // a boss entry left with nothing but its id or name merges to nothing: drop it
        entries.retain(|b| b.as_table().is_none_or(|t| t.keys().any(|k| k != "id" && k != "name")));
        if entries.is_empty() {
            table.remove("boss");
        }
        split.rewritten = Some(table);
    }
    Ok((text, split))
}

#[cfg(test)]
#[path = "timer_prefs_migration_tests.rs"]
mod tests;
