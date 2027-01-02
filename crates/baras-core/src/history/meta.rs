//! `~/.config/baras/library.json`: the one history file a re-parse never touches. Logs key by filename,
//! pulls by `filename#start_ms`, so metadata follows the pull through definition changes and backfills.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use baras_types::history::{AreaUpload, ContentTag, LOG_NOTE_MAX, LogMeta, ParselyUpload, PullMeta, RunMeta};

pub(crate) const META_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LibraryMeta {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub logs: BTreeMap<String, LogMeta>,
    #[serde(default)]
    pub pulls: BTreeMap<String, PullMeta>,
    /// Operation runs, keyed by `filename#start_ms` of the run's first pull
    #[serde(default)]
    pub runs: BTreeMap<String, RunMeta>,
    /// A log holding any of these is never auto- or bulk-deleted (favorites are the per-log equivalent)
    #[serde(default)]
    pub retain: Vec<ContentTag>,
}

fn pull_key(filename: &str, start_ms: i64) -> String {
    format!("{filename}#{start_ms}")
}

fn meta_path() -> PathBuf {
    crate::paths::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("library.json")
}

impl LibraryMeta {
    pub fn load() -> Self {
        crate::user_files::read_json(&meta_path()).unwrap_or_default()
    }

    /// Favorites and retained content are then unknown, so no cleanup may run
    pub fn is_unreadable() -> bool {
        crate::user_files::is_unreadable(&meta_path())
    }

    /// Atomic; empty entries are dropped first so the file only holds real user data.
    pub fn save(&mut self) -> std::io::Result<()> {
        self.version = META_VERSION;
        self.logs.retain(|_, m| !m.is_empty());
        self.pulls.retain(|_, m| !m.is_empty());
        self.runs.retain(|_, m| !m.is_empty());
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let path = meta_path();
        crate::user_files::may_write(&path)?;
        baras_engine::atomic_write::write_atomic(&path, &bytes)
    }

    pub fn log(&self, filename: &str) -> Option<&LogMeta> {
        self.logs.get(filename)
    }

    pub(crate) fn log_mut(&mut self, filename: &str) -> &mut LogMeta {
        self.logs.entry(filename.to_string()).or_default()
    }

    pub(crate) fn pull(&self, filename: &str, start_ms: i64) -> Option<&PullMeta> {
        self.pulls.get(&pull_key(filename, start_ms))
    }

    pub(crate) fn pull_mut(&mut self, filename: &str, start_ms: i64) -> &mut PullMeta {
        self.pulls.entry(pull_key(filename, start_ms)).or_default()
    }

    pub fn run(&self, filename: &str, start_ms: i64) -> Option<&RunMeta> {
        self.runs.get(&pull_key(filename, start_ms))
    }

    pub fn set_run(&mut self, filename: &str, start_ms: i64, mut meta: RunMeta) {
        meta.note = meta.note.chars().take(LOG_NOTE_MAX).collect();
        let key = pull_key(filename, start_ms);
        if meta.is_empty() {
            self.runs.remove(&key);
        } else {
            self.runs.insert(key, meta);
        }
    }

    pub fn run_tags_for_log(&self, filename: &str) -> Vec<String> {
        let prefix = format!("{filename}#");
        let mut tags: Vec<String> = self
            .runs
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
            .flat_map(|(_, m)| m.tags.iter().cloned())
            .collect();
        tags.sort();
        tags.dedup();
        tags
    }

    pub fn remove_run_tag_for_log(&mut self, filename: &str, tag: &str) {
        let prefix = format!("{filename}#");
        self.runs.retain(|k, m| {
            if k.starts_with(&prefix) {
                m.tags.retain(|t| t != tag);
            }
            !m.is_empty()
        });
    }

    pub fn run_tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = self.runs.values().flat_map(|m| m.tags.iter().cloned()).collect();
        tags.sort();
        tags.dedup();
        tags
    }

    /// Tags are deduplicated and the note capped; `save` drops the entry once nothing is left.
    pub fn set_log_meta(&mut self, filename: &str, mut tags: Vec<String>, note: &str) {
        tags.retain(|t| !t.trim().is_empty());
        tags.dedup();
        let log = self.log_mut(filename);
        log.tags = tags;
        log.note = note.trim().chars().take(LOG_NOTE_MAX).collect();
    }

    pub(crate) fn is_favorite(&self, filename: &str) -> bool {
        self.logs.get(filename).is_some_and(|m| m.favorite)
    }

    pub fn set_favorite(&mut self, filename: &str, favorite: bool) {
        self.log_mut(filename).favorite = favorite;
    }

    pub(crate) fn pulls_of(&self, filename: &str) -> impl Iterator<Item = (i64, &PullMeta)> {
        let prefix = format!("{filename}#");
        self.pulls
            .range(prefix.clone()..)
            .take_while(move |(k, _)| k.starts_with(&prefix))
            .filter_map(|(k, m)| k.rsplit_once('#')?.1.parse().ok().map(|ms| (ms, m)))
    }

    pub fn pull_parsely_count(&self, filename: &str) -> u32 {
        self.pulls_of(filename).filter(|(_, m)| m.parsely.is_some()).count() as u32
    }

    /// Of the pull's own upload
    pub fn pull_parsely_link(&self, filename: &str, start_ms: i64) -> Option<&str> {
        let upload = self.pull(filename, start_ms)?.parsely.as_ref()?;
        Some(upload.link.as_str())
    }

    /// Its own upload first, else the whole-log upload
    pub fn parsely_link_for(&self, filename: &str, start_ms: i64) -> Option<&str> {
        self.pull_parsely_link(filename, start_ms).or_else(|| {
            let upload = self.log(filename)?.parsely.as_ref()?;
            Some(upload.link.as_str())
        })
    }

    pub fn set_log_parsely(&mut self, filename: &str, upload: ParselyUpload) {
        self.log_mut(filename).parsely = Some(upload);
    }

    /// Replaces an earlier upload of the same visit, made before its later pulls
    pub fn set_area_parsely(&mut self, filename: &str, area: AreaUpload) {
        let areas = &mut self.log_mut(filename).areas;
        areas.retain(|a| a.start_line != area.start_line);
        areas.push(area);
    }

    pub fn is_pull_hidden(&self, filename: &str, start_ms: i64) -> bool {
        self.pull(filename, start_ms).is_some_and(|m| m.excluded)
    }

    pub fn set_pull_hidden(&mut self, filename: &str, start_ms: i64, hidden: bool) {
        self.pull_mut(filename, start_ms).excluded = hidden;
        let key = pull_key(filename, start_ms);
        if self.pulls.get(&key).is_some_and(|m| m.is_empty()) {
            self.pulls.remove(&key);
        }
    }

    pub fn set_pull_parsely(&mut self, filename: &str, start_ms: i64, upload: ParselyUpload) {
        self.pull_mut(filename, start_ms).parsely = Some(upload);
    }

    /// Existing entries win. True if anything was added.
    pub fn merge_legacy_parsely<'a>(&mut self, links: impl IntoIterator<Item = (&'a str, i64, &'a str)>) -> bool {
        let mut changed = false;
        for (filename, start_ms, link) in links {
            let meta = self.pull_mut(filename, start_ms);
            if meta.parsely.is_none() {
                meta.parsely = Some(ParselyUpload {
                    link: link.to_string(),
                    uploaded_at: String::new(),
                    source_len: None,
                    visibility: 0,
                });
                changed = true;
            }
        }
        changed
    }

    /// Favorites are never deleted, so this is only reached for non-favorites.
    pub(crate) fn remove_log(&mut self, filename: &str) {
        self.logs.remove(filename);
        let prefix = format!("{filename}#");
        self.pulls.retain(|k, _| !k.starts_with(&prefix));
        self.runs.retain(|k, _| !k.starts_with(&prefix));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_area_upload_alone_keeps_its_log_entry_and_replaces_the_earlier_one() {
        let area = |end_line, link: &str| AreaUpload {
            start_line: 10,
            end_line,
            upload: ParselyUpload {
                link: link.into(),
                uploaded_at: String::new(),
                source_len: None,
                visibility: 1,
            },
        };
        let mut meta = LibraryMeta::default();
        meta.set_area_parsely("a.txt", area(20, "old"));
        meta.set_area_parsely("a.txt", area(30, "new"));
        assert!(!meta.logs["a.txt"].is_empty());

        let saved = serde_json::to_string(&meta).unwrap();
        let read: LibraryMeta = serde_json::from_str(&saved).unwrap();
        assert_eq!(read.logs["a.txt"].areas, [area(30, "new")]);
    }
}
