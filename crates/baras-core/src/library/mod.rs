//! A combat log owns several artifacts: the file itself, its entry in
//! `KnownLogs`, a parquet session dir under the data
//! cache, a history JSON, and user metadata in `library.json`; deleting goes through here only.
//!
//! Removal is two-step: `plan` is a pure dry run of the cleanup rules over
//! the indexes, then the service acts on exactly what the plan listed:
//! `compress_log` + `commit` per archive, `delete` for the rest.

mod archive;
mod relocate;

use baras_engine::shown;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;

use baras_types::history::{CleanupCandidate, CleanupPlan, ContentTag, DeleteReport, LogCleanup, PullRow};

pub use archive::{
    ARCHIVE_DIR_ENV, ArchivedLog, Compressed, archive_dir, archive_path, archive_reachable, archived_log,
    archived_logs, commit, compress_log, default_archive_path, restore, set_archive_dir, set_archive_dir_from_env,
    sweep_partial,
};
pub use relocate::{copy_replace, move_archives, validate_archive_dir};

use crate::history::{DUMMY_GROUP, LibraryMeta, LogFacts, PullIndex, history_file_for};
use crate::log_folder::{FileAreaEntry, KnownLogs, parse_log_filename};
use crate::session_folders::data_dir;
use baras_engine::facts::AreaCatalog;
use baras_engine::game_data::{Difficulty, is_pvp_area};
use baras_engine::log::LogContents;

/// None when nothing has looked at it yet, or no definitions tell which areas count. The history's list wins over
/// the log's own; only defined areas and PvP maps count, plus any recorded visit (a resumed log has no `AreaEntered` for it).
pub fn log_areas(
    contents: Option<&LogContents>,
    facts: Option<LogFacts<'_>>,
    catalog: &AreaCatalog,
) -> Option<Vec<FileAreaEntry>> {
    if catalog.is_empty() {
        return None;
    }
    let recorded = facts.map(|f| f.areas).filter(|a| !a.is_empty());
    let seen = recorded.or(contents.map(|c| c.areas.as_slice()))?;
    let mut areas: Vec<FileAreaEntry> = seen
        .iter()
        .filter(|a| catalog.area(a.area_id).is_some() || is_pvp_area(a.area_id))
        .map(|a| FileAreaEntry {
            area_id: a.area_id,
            area_name: a.area_name.clone(),
            difficulty_id: a.difficulty_id,
            difficulty_name: a.difficulty.clone(),
        })
        .collect();
    for v in facts.map_or(&[][..], |f| f.visits) {
        if !areas
            .iter()
            .any(|a| a.area_id == v.area_id && a.difficulty_id == v.difficulty_id)
        {
            areas.push(FileAreaEntry {
                area_id: v.area_id,
                area_name: v.area_name.clone(),
                difficulty_id: v.difficulty_id,
                difficulty_name: v.difficulty.clone(),
            });
        }
    }
    Some(areas)
}

/// `Empty` when neither says anything, so every log carries a tag and retention is purely tag-based.
pub fn content_tags(areas: &[FileAreaEntry], rows: &[PullRow]) -> Vec<ContentTag> {
    let mut tags: Vec<ContentTag> = areas.iter().map(area_tag).collect();
    if rows.iter().any(|r| r.operation == DUMMY_GROUP) {
        tags.push(ContentTag::Dummy);
    }
    // Pulls are only recorded for defined bosses and dummies, so a recorded
    // pull that is neither raid, flashpoint nor dummy is a world/lair boss
    if rows
        .iter()
        .any(|r| !r.is_operation && !r.is_flashpoint && r.operation != DUMMY_GROUP)
    {
        tags.push(ContentTag::WorldBoss);
    }
    if tags.is_empty() {
        tags.push(ContentTag::Empty);
    }
    tags.sort();
    tags.dedup();
    tags
}

fn area_tag(area: &FileAreaEntry) -> ContentTag {
    if is_pvp_area(area.area_id) {
        return ContentTag::Pvp;
    }
    match Difficulty::from_difficulty_id(area.difficulty_id) {
        Some(Difficulty::Master4) => ContentTag::MasterFlashpoint,
        Some(Difficulty::Veteran4) => ContentTag::VeteranFlashpoint,
        Some(Difficulty::Story8 | Difficulty::Story16) => ContentTag::StoryOps,
        Some(Difficulty::Veteran8 | Difficulty::Veteran16) => ContentTag::VeteranOps,
        Some(Difficulty::Master8 | Difficulty::Master16) => ContentTag::MasterOps,
        Some(Difficulty::Story4) | None => ContentTag::Other,
    }
}

pub struct LibraryView<'a> {
    pub logs: &'a KnownLogs,
    pub archived: &'a [ArchivedLog],
    pub pulls: &'a PullIndex,
    pub meta: &'a LibraryMeta,
    pub catalog: &'a AreaCatalog,
    pub live: Option<&'a Path>,
}

#[derive(PartialEq)]
enum Action {
    Archive,
    Delete,
}

/// Deletion wins over archival; the size rule leaves today's logs alone (the game may come back to one).
fn rule_for(rules: &LogCleanup, age_days: i64, size: u64) -> Option<Action> {
    if rules.delete_after_days.is_some_and(|d| age_days > i64::from(d)) {
        return Some(Action::Delete);
    }
    if rules.delete_smaller_than > 0 && size < rules.delete_smaller_than && age_days >= 1 {
        return Some(Action::Delete);
    }
    if archive_due(rules, age_days) {
        return Some(Action::Archive);
    }
    None
}

fn archive_due(rules: &LogCleanup, age_days: i64) -> bool {
    rules.archive_after_days.is_some_and(|d| age_days > i64::from(d))
}

/// Retention only shields from deletion: a due retained log is archived if the archive rule covers it,
/// else kept raw. A non-empty log with unknown areas is left alone until known. None = kept.
fn retained_action(
    action: Action,
    tags: &[ContentTag],
    indexed: bool,
    size: u64,
    rules: &LogCleanup,
    age_days: i64,
    retain: &[ContentTag],
) -> Option<Action> {
    if retain.is_empty() {
        return Some(action);
    }
    if !indexed && size > 0 {
        return None;
    }
    if action == Action::Archive || !tags.iter().any(|t| retain.contains(t)) {
        return Some(action);
    }
    archive_due(rules, age_days).then_some(Action::Archive)
}

pub fn plan(view: &LibraryView<'_>, rules: &LogCleanup, today: NaiveDate) -> CleanupPlan {
    let mut out = CleanupPlan::default();
    let mut consider = |path: &Path,
                        filename: &str,
                        contents: Option<&LogContents>,
                        date: NaiveDate,
                        size: u64,
                        action: Action,
                        age: i64| {
        if view.live.is_some_and(|l| l == path) {
            out.skipped_live += 1;
            return;
        }
        if view.meta.is_favorite(filename) {
            out.skipped_favorites += 1;
            return;
        }
        let areas = log_areas(contents, view.pulls.facts_for(filename), view.catalog);
        let content = content_tags(areas.as_deref().unwrap_or_default(), view.pulls.rows_for(filename));
        let Some(action) = retained_action(action, &content, areas.is_some(), size, rules, age, &view.meta.retain)
        else {
            out.kept += 1;
            return;
        };
        let candidate = CleanupCandidate {
            path: path.to_string_lossy().into_owned(),
            filename: filename.to_owned(),
            date: date.to_string(),
            size,
            content,
        };
        match action {
            Action::Archive => {
                out.archive_bytes += size;
                out.archive.push(candidate);
            }
            Action::Delete => {
                out.delete_bytes += size;
                out.delete.push(candidate);
            }
        }
    };
    for log in view.logs.folder.logs().iter().rev() {
        let date = log.started_at.naive().date();
        let age = today.signed_duration_since(date).num_days();
        if let Some(action) = rule_for(rules, age, log.size) {
            // Read before it grew, it can have been anywhere since: unknown
            let contents = log.current_contents();
            consider(&log.path, log.file_name(), contents, date, log.size, action, age);
        }
    }
    for a in view.archived {
        let Some((date, _)) = parse_log_filename(&a.filename) else {
            continue;
        };
        let age = today.signed_duration_since(date).num_days();
        if rules.delete_after_days.is_some_and(|d| age > i64::from(d)) {
            let contents = view.logs.archived_contents(a);
            consider(
                &a.path,
                &a.filename,
                contents,
                date,
                a.compressed_size,
                Action::Delete,
                age,
            );
        }
    }
    out.archive.sort_by_key(|x| std::cmp::Reverse(x.size));
    out.delete.sort_by_key(|x| std::cmp::Reverse(x.size));
    out
}

pub struct LibraryMut<'a> {
    pub logs: &'a mut KnownLogs,
    pub meta: &'a mut LibraryMeta,
    pub live: Option<&'a Path>,
}

impl LibraryMut<'_> {
    fn removable<'p>(&self, path: &'p Path) -> Option<&'p str> {
        let filename = path.file_name()?.to_str()?;
        let filename = filename.strip_suffix(".zst").unwrap_or(filename);
        (!(self.live.is_some_and(|l| l == path) || self.meta.is_favorite(filename))).then_some(filename)
    }

    fn forget(&mut self, path: &Path, filename: &str) {
        // A log can be in both places, after an interrupted archive
        if path.extension().is_some_and(|ext| ext == archive::EXT) {
            self.logs.archived.remove(filename);
        } else {
            self.logs.folder.remove(path);
        }
        remove_parquet_session(filename);
    }
}

/// `keep_history` leaves the history JSON and pull notes so the pulls stay listed with "log missing".
/// The live log and favorites are refused.
pub fn delete(lib: &mut LibraryMut<'_>, paths: &[PathBuf], keep_history: bool) -> DeleteReport {
    let mut report = DeleteReport::default();
    for path in paths {
        let Some(filename) = lib.removable(path) else {
            report.failed.push(path.to_string_lossy().into_owned());
            continue;
        };
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                tracing::warn!(path = %shown(path), error = %e, "Failed to delete log");
                report.failed.push(path.to_string_lossy().into_owned());
                continue;
            }
        }
        report.deleted += 1;
        report.bytes_freed += size;
        lib.forget(path, filename);
        if !keep_history {
            if let Ok(hf) = history_file_for(filename)
                && let Err(e) = std::fs::remove_file(&hf)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(path = %shown(&hf), error = %e, "History of a deleted log not removed");
            }
            lib.meta.remove_log(filename);
        }
    }
    report
}

fn remove_parquet_session(filename: &str) {
    if let Ok(dir) = data_dir() {
        let session = dir.join(filename);
        if session.is_dir()
            && let Err(e) = std::fs::remove_dir_all(&session)
        {
            tracing::warn!(path = %shown(&session), error = %e, "Fight data of a log not removed");
        }
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod plan_tests;
