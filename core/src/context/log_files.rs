use crate::LogParser;
use crate::context::resolve;
use crate::game_data::effect_type_id;
use crate::log::from_game_name;
use chrono::{NaiveDate, NaiveDateTime};
use encoding_rs::WINDOWS_1252;
use hashbrown::{HashMap, HashSet};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Result;
use std::path::{Path, PathBuf};

pub struct LogFileMetaData {
    pub path: PathBuf,
    pub filename: String,
    pub date: NaiveDate,
    pub created_at: NaiveDateTime,
    pub character_name: Option<String>,
    pub session_number: u32,
    pub is_empty: bool,
    pub file_size: u64,
    pub last_event_time: Option<NaiveDateTime>,
}

impl LogFileMetaData {
    pub fn display_name(&self) -> String {
        match &self.character_name {
            Some(name) => format!("{} Session {}", name, self.session_number),
            None => "Waiting for player...".to_string(),
        }
    }

    pub fn formatted_datetime(&self) -> String {
        self.created_at.format("%Y-%m-%d %-H:%M").to_string()
    }

    pub fn day_of_week(&self) -> String {
        self.created_at.format("%A").to_string()
    }
}

#[derive(Serialize, Deserialize)]
struct CachedEntry {
    filename: String,
    date: NaiveDate,
    created_at: NaiveDateTime,
    character_name: Option<String>,
    file_size: u64,
    last_event_time: Option<NaiveDateTime>,
}

#[derive(Serialize, Deserialize, Default)]
struct DirectoryCache {
    entries: Vec<CachedEntry>,
}

impl DirectoryCache {
    fn load(cache_path: &Path) -> Option<Self> {
        let data = fs::read_to_string(cache_path).ok()?;
        serde_json::from_str(&data).ok()
    }

    fn save(&self, cache_path: &Path) {
        if let Ok(data) = serde_json::to_vec(self)
            && let Err(e) = crate::atomic_write::write_atomic(cache_path, &data)
        {
            tracing::warn!(error = %e, "Failed to save directory cache");
        }
    }
}

#[derive(Default)]
pub struct DirectoryIndex {
    entries: HashMap<PathBuf, LogFileMetaData>,
    session_counts: HashMap<(String, NaiveDate), u32>,
}

impl DirectoryIndex {
    pub fn new() -> Self {
        Self { ..Default::default() }
    }

    pub fn build_index_cached(dir: &Path, cache_path: &Path) -> Result<Self> {
        let mut index = Self::new();

        if !dir.exists() {
            return Ok(index);
        }

        let cached: HashMap<String, CachedEntry> = DirectoryCache::load(cache_path)
            .unwrap_or_default()
            .entries
            .into_iter()
            .map(|e| (e.filename.clone(), e))
            .collect();

        let mut files: Vec<_> = fs::read_dir(dir)?
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path()
                    .file_name()
                    .and_then(|f| f.to_str())
                    .map(|f| f.starts_with("combat_"))
                    .unwrap_or(false)
            })
            .collect();
        files.sort_by_key(|e| e.file_name());

        let mut hits = 0usize;
        for entry in &files {
            let path = entry.path();
            let filename = match path.file_name().and_then(|f| f.to_str()) {
                Some(f) => f.to_string(),
                None => continue,
            };

            if let Some(ce) = cached.get(&filename) {
                let current_size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if current_size == ce.file_size {
                    let session_number =
                        index.compute_session_number(ce.character_name.as_deref().unwrap_or("Unknown"), ce.date);
                    let log_entry = LogFileMetaData {
                        path: path.clone(),
                        filename: ce.filename.clone(),
                        date: ce.date,
                        created_at: ce.created_at,
                        character_name: ce.character_name.clone(),
                        session_number,
                        is_empty: ce.file_size == 0,
                        file_size: ce.file_size,
                        last_event_time: ce.last_event_time,
                    };
                    index.add_entry(log_entry);
                    hits += 1;
                    continue;
                }
            }

            if let Some(log_file) = index.create_entry(&path) {
                index.add_entry(log_file);
            }
        }

        if hits != files.len() || hits != cached.len() {
            index.save_cache(cache_path);
        }

        Ok(index)
    }

    pub(crate) fn build_index_newest(dir: &Path) -> Result<(Self, Option<PathBuf>)> {
        let mut index = Self::new();

        if !dir.exists() {
            return Ok((index, None));
        }

        let mut files: Vec<_> = fs::read_dir(dir)?
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path()
                    .file_name()
                    .and_then(|f| f.to_str())
                    .map(|f| f.starts_with("combat_"))
                    .unwrap_or(false)
            })
            .collect();

        if files.is_empty() {
            return Ok((index, None));
        }

        files.sort_by_key(|e| e.file_name());
        let newest = files.last().unwrap();
        let path = newest.path();

        if let Some(log_file) = index.create_entry(&path) {
            index.add_entry(log_file);
        }

        Ok((index, Some(path)))
    }

    pub fn merge_from(&mut self, other: Self) {
        self.session_counts.clear();
        self.entries.extend(other.entries);

        let mut all_entries: Vec<LogFileMetaData> = self.entries.drain().map(|(_, v)| v).collect();
        all_entries.sort_by_key(|e| e.created_at);

        for mut entry in all_entries {
            entry.session_number =
                self.compute_session_number(entry.character_name.as_deref().unwrap_or("Unknown"), entry.date);
            self.entries.insert(entry.path.clone(), entry);
        }
    }

    pub fn save_cache(&self, cache_path: &Path) {
        let entries: Vec<CachedEntry> = self
            .entries
            .values()
            .map(|e| CachedEntry {
                filename: e.filename.clone(),
                date: e.date,
                created_at: e.created_at,
                character_name: e.character_name.clone(),
                file_size: e.file_size,
                last_event_time: e.last_event_time,
            })
            .collect();

        let cache = DirectoryCache { entries };
        cache.save(cache_path);
    }

    pub fn default_cache_path() -> Option<PathBuf> {
        crate::paths::data_dir().map(|p| p.join("directory_cache.json"))
    }

    pub fn create_entry(&mut self, path: &Path) -> Option<LogFileMetaData> {
        let filename = path.file_name()?.to_str()?.to_string();
        let (date, created_at) = parse_log_filename(&filename)?;
        let metadata = fs::metadata(path).ok()?;
        let file_size = metadata.len();
        let is_empty = file_size == 0;

        let character_name = if !is_empty {
            extract_character_name(path, created_at).ok().flatten()
        } else {
            None
        };

        let last_event_time = if !is_empty {
            extract_last_event_time(path, created_at).ok().flatten()
        } else {
            None
        };

        let session_number = self.compute_session_number(character_name.as_deref().unwrap_or("Unknown"), date);

        Some(LogFileMetaData {
            path: path.to_path_buf(),
            filename,
            date,
            created_at,
            character_name,
            session_number,
            is_empty,
            file_size,
            last_event_time,
        })
    }

    fn add_entry(&mut self, entry: LogFileMetaData) {
        self.entries.insert(entry.path.clone(), entry);
    }

    /// A repeat report (watcher and rescan, or a sync client re-announcing) refreshes size, keeps session number.
    pub fn add_file(&mut self, path: &Path) -> bool {
        if self.entries.contains_key(path) {
            self.refresh_file_size(path);
            return false;
        }
        let Some(entry) = self.create_entry(path) else {
            return false;
        };
        self.entries.insert(entry.path.clone(), entry);
        true
    }

    pub fn remove_file(&mut self, path: &Path) {
        self.entries.remove(path);
    }

    fn compute_session_number(&mut self, character: &str, date: NaiveDate) -> u32 {
        let key = (character.to_string(), date);
        let count = self.session_counts.entry(key).or_insert(0);
        *count += 1;
        *count
    }

    pub fn entries(&self) -> Vec<&LogFileMetaData> {
        let mut entries: Vec<_> = self.entries.values().collect();
        entries.sort_by_key(|x| std::cmp::Reverse(x.created_at));
        entries
    }

    pub fn newest_file(&self) -> Option<&LogFileMetaData> {
        self.entries.values().max_by_key(|e| e.created_at)
    }

    #[cfg(test)]
    pub fn file_metadata(&self, path: &Path) -> Option<&LogFileMetaData> {
        self.entries.get(path)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn total_size(&self) -> u64 {
        self.entries.values().map(|e| e.file_size).sum()
    }

    /// (new logs, indexed logs no longer listed). Nothing until the full index is `ready` (every log but the newest
    /// would look new), nor for an empty listing while logs are indexed (a mount/sync hiccup).
    pub fn diff_listing(&self, listing: &[PathBuf], ready: bool) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let logs: Vec<&PathBuf> = listing.iter().filter(|p| super::watcher::is_combat_log(p)).collect();
        if !ready || (logs.is_empty() && !self.entries.is_empty()) {
            return (Vec::new(), Vec::new());
        }
        let new = logs
            .iter()
            .filter(|p| !self.entries.contains_key(p.as_path()))
            .map(|p| (*p).clone())
            .collect();
        let listed: HashSet<&Path> = logs.iter().map(|p| p.as_path()).collect();
        let gone = self
            .entries
            .keys()
            .filter(|p| !listed.contains(p.as_path()))
            .cloned()
            .collect();
        (new, gone)
    }

    /// Cleanup calls this first: its small-log rule must never judge a finished log by a size read while it grew.
    pub fn refresh_file_sizes(&mut self) {
        for entry in self.entries.values_mut() {
            if let Ok(metadata) = fs::metadata(&entry.path) {
                entry.file_size = metadata.len();
                entry.is_empty = entry.file_size == 0;
            }
        }
    }

    pub fn refresh_file_size(&mut self, path: &Path) {
        if let Some(entry) = self.entries.get_mut(path)
            && let Ok(metadata) = fs::metadata(path)
        {
            entry.file_size = metadata.len();
            entry.is_empty = entry.file_size == 0;
        }
    }

    pub fn refresh_missing_character(&mut self, path: &Path) -> bool {
        let Some(entry) = self.entries.get_mut(path) else {
            return false;
        };
        if entry.character_name.is_some() {
            return false;
        }
        let Ok(metadata) = fs::metadata(path) else {
            return false;
        };
        let current_size = metadata.len();
        if current_size == 0 || !(entry.is_empty || current_size > entry.file_size) {
            return false;
        }
        entry.file_size = current_size;
        entry.is_empty = false;
        let Ok(Some(name)) = extract_character_name(&entry.path, entry.created_at) else {
            return false;
        };
        tracing::debug!(path = %entry.path.display(), character = %name, "Re-read character name from file");
        entry.character_name = Some(name);
        true
    }
}

/// Only names exactly as the game writes them: cleanup rules archive and delete what is listed, so a log the player
/// renamed to keep must not be. `LogDate::from_name` reads those too.
pub fn parse_log_filename(filename: &str) -> Option<(NaiveDate, NaiveDateTime)> {
    from_game_name(filename).map(|started| (started.date(), started))
}

const CHECK_N_LINES: usize = 25;
const READ_LIMIT: usize = 32 * 1024;

pub(crate) fn extract_character_name(path: &Path, session_date: NaiveDateTime) -> Result<Option<String>> {
    use std::io::Read;

    let file = fs::File::open(path)?;
    let mut reader = std::io::BufReader::new(file);
    let mut buffer = vec![0u8; READ_LIMIT];
    let bytes_read = reader.read(&mut buffer)?;
    buffer.truncate(bytes_read);

    let (content, _, _) = WINDOWS_1252.decode(&buffer);
    let parser = LogParser::for_file(path, session_date);

    for (idx, line) in content.lines().take(CHECK_N_LINES).enumerate() {
        if let Some(event) = &parser.parse_line(idx as u64, line)
            && event.effect.type_id == effect_type_id::DISCIPLINECHANGED
        {
            return Ok(Some(resolve(event.source_entity.name).to_string()));
        }
    }
    // A log resumed mid-instance never names its character: use the one its session recovered
    Ok(path
        .file_name()
        .and_then(|f| f.to_str())
        .and_then(|f| crate::history::history_file_for(f).ok())
        .and_then(|h| crate::history::HistoryHeader::read(&h).ok())
        .and_then(|h| h.character_name))
}

const TAIL_READ_SIZE: usize = 2048;

pub fn extract_last_event_time(path: &Path, session_date: NaiveDateTime) -> Result<Option<NaiveDateTime>> {
    use std::io::{Read, Seek, SeekFrom};

    let mut file = fs::File::open(path)?;
    let file_len = file.metadata()?.len();
    if file_len == 0 {
        return Ok(None);
    }

    let read_size = (file_len as usize).min(TAIL_READ_SIZE);
    let seek_pos = file_len.saturating_sub(read_size as u64);
    file.seek(SeekFrom::Start(seek_pos))?;

    let mut buffer = vec![0u8; read_size];
    let bytes_read = file.read(&mut buffer)?;
    buffer.truncate(bytes_read);

    let (content, _, _) = WINDOWS_1252.decode(&buffer);
    let parser = LogParser::for_file(path, session_date);

    for line in content.lines().rev() {
        let trimmed = line.trim();
        if !trimmed.is_empty()
            && let Some(event) = parser.parse_line(0, trimmed)
        {
            return Ok(Some(event.timestamp));
        }
    }
    Ok(None)
}

#[cfg(test)]
#[path = "log_files_tests.rs"]
mod tests;
