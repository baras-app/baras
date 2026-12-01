use crate::LogParser;
use crate::context::resolve;
use crate::game_data::effect_type_id;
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
    /// Timestamp of the last event in the log file (parsed from the last line)
    pub last_event_time: Option<NaiveDateTime>,
}

impl LogFileMetaData {
    /// Display name without date (date shown separately as title)
    pub fn display_name(&self) -> String {
        match &self.character_name {
            Some(name) => format!("{} Session {}", name, self.session_number),
            None => "Waiting for player...".to_string(),
        }
    }

    /// Formatted timestamp for display (date + time)
    pub fn formatted_datetime(&self) -> String {
        self.created_at.format("%Y-%m-%d %-H:%M").to_string()
    }

    /// Day of week for display (e.g., "Sunday")
    pub fn day_of_week(&self) -> String {
        self.created_at.format("%A").to_string()
    }
}

/// Serializable cache entry for persisting index data to disk.
/// Avoids re-opening every log file on startup.
#[derive(Serialize, Deserialize)]
struct CachedEntry {
    filename: String,
    date: NaiveDate,
    created_at: NaiveDateTime,
    character_name: Option<String>,
    file_size: u64,
    last_event_time: Option<NaiveDateTime>,
}

/// On-disk cache format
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

    pub fn build_index(dir: &Path) -> Result<Self> {
        let mut index = Self::new();

        if !dir.exists() {
            return Ok(index);
        }
        //get all files starting with combat and sort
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
        for entry in files {
            let path = entry.path();
            if let Some(log_file) = index.create_entry(&path) {
                index.add_entry(log_file);
            }
        }
        Ok(index)
    }

    /// Build the index using a disk cache for previously-seen files.
    /// Only re-opens files that are new or whose size has changed.
    /// Saves the updated cache to disk when done.
    pub fn build_index_cached(dir: &Path, cache_path: &Path) -> Result<Self> {
        let mut index = Self::new();

        if !dir.exists() {
            return Ok(index);
        }

        // Load existing cache into a lookup map (filename -> cached entry)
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

            // Try to use cached data if file size hasn't changed
            if let Some(ce) = cached.get(&filename) {
                let current_size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if current_size == ce.file_size {
                    // Cache hit - reconstruct entry without opening the file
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

            // Cache miss or size changed - do the full extraction
            if let Some(log_file) = index.create_entry(&path) {
                index.add_entry(log_file);
            }
        }

        // Rewrite only when something changed: a miss, or a cached log gone
        if hits != files.len() || hits != cached.len() {
            index.save_cache(cache_path);
        }

        Ok(index)
    }

    /// Quick-index only the newest file in the directory (by filename sort order).
    /// Returns the index and the path of the newest file, if any.
    pub fn build_index_newest(dir: &Path) -> Result<(Self, Option<PathBuf>)> {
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

    /// Merge entries from another index into this one, replacing existing entries.
    pub fn merge_from(&mut self, other: Self) {
        // Reset session counts and recompute for the merged set
        self.session_counts.clear();
        self.entries.extend(other.entries);

        // Recompute all session numbers after merge
        // Collect entries sorted by created_at to get consistent numbering
        let mut all_entries: Vec<LogFileMetaData> = self.entries.drain().map(|(_, v)| v).collect();
        all_entries.sort_by_key(|e| e.created_at);

        for mut entry in all_entries {
            entry.session_number =
                self.compute_session_number(entry.character_name.as_deref().unwrap_or("Unknown"), entry.date);
            self.entries.insert(entry.path.clone(), entry);
        }
    }

    /// Persist current index state to a JSON cache file.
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

    /// Default path for the directory index cache file.
    pub fn default_cache_path() -> Option<PathBuf> {
        crate::paths::config_dir().map(|p| p.join("directory_cache.json"))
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

    /// Index a log the watcher or a rescan reported. True only when it was
    /// not indexed yet: a repeat report (watcher and rescan, or a sync client
    /// re-announcing a file) refreshes its size and keeps its session number.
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

    // Accessor methods

    //Return all entries sorted ascending by created_at
    pub fn entries(&self) -> Vec<&LogFileMetaData> {
        let mut entries: Vec<_> = self.entries.values().collect();
        entries.sort_by_key(|x| std::cmp::Reverse(x.created_at));
        entries
    }

    pub fn character_entries(&self, name: &str) -> Vec<&LogFileMetaData> {
        let name_lower = name.to_lowercase();
        let mut entries: Vec<_> = self
            .entries
            .values()
            .filter(|e| {
                e.character_name
                    .as_ref()
                    .map(|n| n.to_lowercase().contains(&name_lower))
                    .unwrap_or(false)
            })
            .collect();
        entries.sort_by_key(|x| std::cmp::Reverse(x.created_at));
        entries
    }

    pub fn newest_file(&self) -> Option<&LogFileMetaData> {
        self.entries.values().max_by_key(|e| e.created_at)
    }

    /// Look up metadata for a specific file by path
    pub fn file_metadata(&self, path: &Path) -> Option<&LogFileMetaData> {
        self.entries.get(path)
    }

    /// Get entry count
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Get total size of all indexed files in bytes
    pub fn total_size(&self) -> u64 {
        self.entries.values().map(|e| e.file_size).sum()
    }

    /// What a folder listing says changed: (logs not indexed yet, indexed logs
    /// no longer listed). Nothing until the full index is `ready` (before
    /// that, every log but the newest would look new), and nothing for an
    /// empty listing while logs are indexed (a mount or sync hiccup, not
    /// every log deleted at once).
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

    /// Re-stat every log. Cleanup calls this before planning: its small-log
    /// rule must never judge a finished log by a size read while it grew.
    pub fn refresh_file_sizes(&mut self) {
        for entry in self.entries.values_mut() {
            if let Ok(metadata) = fs::metadata(&entry.path) {
                entry.file_size = metadata.len();
                entry.is_empty = entry.file_size == 0;
            }
        }
    }

    /// Re-stat one log (the live one grows; the rest are finished)
    pub fn refresh_file_size(&mut self, path: &Path) {
        if let Some(entry) = self.entries.get_mut(path)
            && let Ok(metadata) = fs::metadata(path)
        {
            entry.file_size = metadata.len();
            entry.is_empty = entry.file_size == 0;
        }
    }

    /// Re-attempt character extraction for one log that had none, once it
    /// has grown. True when a name was found.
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

pub fn parse_log_filename(filename: &str) -> Option<(NaiveDate, NaiveDateTime)> {
    let stem = filename.strip_suffix(".txt").unwrap_or(filename);
    let filedate = stem.strip_prefix("combat_");

    let date_stamp = NaiveDateTime::parse_from_str(filedate?, "%Y-%m-%d_%H_%M_%S_%f").ok()?;

    Some((date_stamp.date(), date_stamp))
}

const CHECK_N_LINES: usize = 25;
/// Read only the first 32KB - enough for 25+ lines (lines are ~200-500 bytes)
const READ_LIMIT: usize = 32 * 1024;

pub fn extract_character_name(path: &Path, session_date: NaiveDateTime) -> Result<Option<String>> {
    use std::io::Read;

    // Only read the first 32KB instead of the entire file
    let file = fs::File::open(path)?;
    let mut reader = std::io::BufReader::new(file);
    let mut buffer = vec![0u8; READ_LIMIT];
    let bytes_read = reader.read(&mut buffer)?;
    buffer.truncate(bytes_read);

    let (content, _, _) = WINDOWS_1252.decode(&buffer);
    let parser = LogParser::for_file(path, session_date);

    // Take first 25 lines. If not in first 25 something is probably wrong
    for (idx, line) in content.lines().take(CHECK_N_LINES).enumerate() {
        if let Some(event) = &parser.parse_line(idx as u64, line)
            && event.effect.type_id == effect_type_id::DISCIPLINECHANGED
        {
            return Ok(Some(resolve(event.source_entity.name).to_string()));
        }
    }
    // A log resumed mid-instance never names its character: use the one
    // its session recovered (see `history::AreaResume`)
    Ok(path
        .file_name()
        .and_then(|f| f.to_str())
        .and_then(|f| crate::history::history_file_for(f).ok())
        .and_then(|h| crate::history::HistoryHeader::read(&h).ok())
        .and_then(|h| h.character_name))
}

/// Read the last line of a log file and extract its timestamp.
/// Used to detect stale sessions at startup (files with no recent activity).
/// Reads only the last 2KB of the file to minimize I/O.
const TAIL_READ_SIZE: usize = 2048;

pub fn extract_last_event_time(path: &Path, session_date: NaiveDateTime) -> Result<Option<NaiveDateTime>> {
    use std::io::{Read, Seek, SeekFrom};

    let mut file = fs::File::open(path)?;
    let file_len = file.metadata()?.len();
    if file_len == 0 {
        return Ok(None);
    }

    // Read last 2KB — a single log line is ~200-500 bytes, so this gives plenty of margin
    let read_size = (file_len as usize).min(TAIL_READ_SIZE);
    let seek_pos = file_len.saturating_sub(read_size as u64);
    file.seek(SeekFrom::Start(seek_pos))?;

    let mut buffer = vec![0u8; read_size];
    let bytes_read = file.read(&mut buffer)?;
    buffer.truncate(bytes_read);

    let (content, _, _) = WINDOWS_1252.decode(&buffer);
    let parser = LogParser::for_file(path, session_date);

    // Find last non-empty line and parse its timestamp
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
