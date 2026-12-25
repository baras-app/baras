use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Result as IoResult;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use encoding_rs::WINDOWS_1252;
use serde::{Deserialize, Serialize};

use baras_engine::game_data::{Difficulty, PvpAreaKind, Tier, pvp_area_kind};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileAreaEntry {
    pub area_id: i64,
    pub area_name: String,
    pub difficulty_id: i64,
    pub difficulty_name: String,
}

impl FileAreaEntry {
    /// Shorthand for 8/16 player content: "8 Player Master" -> "Dread Palace NiM 8"; 4-player kept as-is.
    pub fn display_name(&self) -> String {
        match Difficulty::of_log(self.difficulty_id, &self.difficulty_name) {
            Some(d) if d.group_size() != 4 => format!("{} {} {}", self.area_name, d.tier().short(), d.group_size()),
            _ if self.difficulty_name.is_empty() => self.area_name.clone(),
            _ => format!("{} {}", self.area_name, self.difficulty_name),
        }
    }

    /// Language-independent: "arena"/"warzone" for PvP maps, "fp" for 4-player, "nim"/"hm"/"sm" for 8/16.
    pub fn difficulty_tier(&self) -> Option<&'static str> {
        match pvp_area_kind(self.area_id) {
            Some(PvpAreaKind::Arena) => return Some("arena"),
            Some(PvpAreaKind::Warzone) => return Some("warzone"),
            None => {}
        }
        let difficulty = Difficulty::of_log(self.difficulty_id, &self.difficulty_name)?;
        Some(match difficulty.tier() {
            _ if difficulty.group_size() == 4 => "fp",
            Tier::Master => "nim",
            Tier::Veteran => "hm",
            Tier::Story => "sm",
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileAreaIndex {
    pub modified_secs: u64,
    pub areas: Vec<FileAreaEntry>,
    #[serde(default)]
    pub scanned_with: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LogAreaCache {
    pub version: u32,
    pub entries: HashMap<PathBuf, FileAreaIndex>,
}

const CACHE_VERSION: u32 = 1;

/// Bump when the scanner keeps different areas: older entries are re-scanned one file at a time.
pub const SCAN_VERSION: u32 = 2;

impl LogAreaCache {
    pub fn new() -> Self {
        Self {
            version: CACHE_VERSION,
            entries: HashMap::new(),
        }
    }

    pub fn load_from_disk(cache_path: &Path) -> Self {
        match fs::read_to_string(cache_path) {
            Ok(content) => match serde_json::from_str::<LogAreaCache>(&content) {
                Ok(cache) if cache.version == CACHE_VERSION => cache,
                Ok(_) => {
                    tracing::info!("Area cache version mismatch, rebuilding");
                    Self::new()
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Failed to parse area cache, rebuilding");
                    Self::new()
                }
            },
            Err(_) => Self::new(),
        }
    }

    pub fn save_to_disk(&self, cache_path: &Path) -> IoResult<()> {
        let content = serde_json::to_vec(self)?;
        baras_engine::atomic_write::write_atomic(cache_path, &content)
    }

    pub fn get(&self, path: &Path) -> Option<&FileAreaIndex> {
        self.entries.get(path)
    }

    pub fn insert(&mut self, path: PathBuf, index: FileAreaIndex) {
        self.entries.insert(path, index);
    }

    pub fn needs_update(&self, path: &Path, current_modified: SystemTime) -> bool {
        let current_secs = current_modified
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        match self.entries.get(path) {
            Some(entry) => entry.modified_secs != current_secs || entry.scanned_with != SCAN_VERSION,
            None => true,
        }
    }

    pub fn remove(&mut self, path: &Path) {
        self.entries.remove(path);
    }

    /// With `keep_archives`, archive entries stay: an unplugged or mid-move archive folder must not lose
    /// classifications that can't be rebuilt.
    pub fn prune_missing(&mut self, keep_archives: bool) {
        self.entries
            .retain(|path, _| path.exists() || (keep_archives && path.extension().is_some_and(|x| x == "zst")));
    }

    pub fn absorb(&mut self, scanned: Vec<(PathBuf, FileAreaIndex)>) {
        self.entries.extend(scanned);
    }

    pub fn rekey(&mut self, moved: &[(PathBuf, PathBuf)]) {
        for (old, new) in moved {
            if let Some(entry) = self.entries.remove(old) {
                self.entries.insert(new.clone(), entry);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Area Extraction
// ─────────────────────────────────────────────────────────────────────────────

const MARKER_BYTES: &[u8] = b"{836045448953664}";

const AREA_ENTERED_MARKER: &str = "{836045448953664}";

pub fn extract_areas_from_file(path: &Path, known_area_ids: &HashSet<i64>) -> IoResult<Vec<FileAreaEntry>> {
    let bytes = fs::read(path)?;
    let mut areas = Vec::new();
    let mut seen: HashSet<(i64, i64)> = HashSet::new(); // (area_id, difficulty_id)

    // SIMD search over the whole file; only the few marker lines are decoded (Windows-1252)
    for hit in memchr::memmem::find_iter(&bytes, MARKER_BYTES) {
        let line_start = memchr::memrchr(b'\n', &bytes[..hit]).map_or(0, |i| i + 1);
        let line_end = memchr::memchr(b'\n', &bytes[hit..]).map_or(bytes.len(), |i| hit + i);
        let (line, _, _) = WINDOWS_1252.decode(&bytes[line_start..line_end]);
        if let Some(entry) = parse_area_entered_line(&line)
            && known_area_ids.contains(&entry.area_id)
            && seen.insert((entry.area_id, entry.difficulty_id))
        {
            areas.push(entry);
        }
    }

    Ok(areas)
}

fn parse_area_entered_line(line: &str) -> Option<FileAreaEntry> {
    let marker_pos = line.find(AREA_ENTERED_MARKER)?;

    let segment_start = line[..marker_pos].rfind('[')?;

    let segment_end = line[marker_pos..].find(']').map(|p| marker_pos + p)?;

    let segment = &line[segment_start + 1..segment_end];

    let colon_pos = segment.find(':')?;
    let content = segment[colon_pos + 1..].trim();

    let mut brace_positions: Vec<(usize, usize)> = Vec::new();
    let mut pos = 0;
    while let Some(start) = content[pos..].find('{') {
        let abs_start = pos + start;
        if let Some(end) = content[abs_start..].find('}') {
            let abs_end = abs_start + end;
            brace_positions.push((abs_start, abs_end));
            pos = abs_end + 1;
        } else {
            break;
        }
    }

    if brace_positions.is_empty() {
        return None;
    }

    let (area_id_start, area_id_end) = brace_positions[0];
    let area_id: i64 = content[area_id_start + 1..area_id_end].parse().ok()?;
    let area_name = content[..area_id_start].trim().to_string();

    let (difficulty_name, difficulty_id) = if brace_positions.len() >= 2 {
        let (diff_id_start, diff_id_end) = brace_positions[1];
        let diff_id: i64 = content[diff_id_start + 1..diff_id_end].parse().ok()?;
        let diff_name = content[area_id_end + 1..diff_id_start].trim().to_string();
        (diff_name, diff_id)
    } else {
        (String::new(), 0)
    };

    Some(FileAreaEntry {
        area_id,
        area_name,
        difficulty_id,
        difficulty_name,
    })
}

pub fn default_cache_path() -> Option<PathBuf> {
    crate::paths::data_dir().map(|p| p.join("area_cache.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_area_entered_with_difficulty() {
        let line = r#"[18:28:08.183] [@Jerran Zeva#689501114780828|(-8.56,3.11,-0.98,358.89)|(426912/442951)] [] [] [AreaEntered {836045448953664}: The Dread Palace {137438993410} 8 Player Master {836045448953655}] (he3000) <v7.0.0b>"#;

        let entry = parse_area_entered_line(line).expect("Should parse");
        assert_eq!(entry.area_name, "The Dread Palace");
        assert_eq!(entry.area_id, 137438993410);
        assert_eq!(entry.difficulty_name, "8 Player Master");
        assert_eq!(entry.difficulty_id, 836045448953655);
        assert_eq!(entry.display_name(), "The Dread Palace NiM 8");
    }

    #[test]
    fn test_parse_area_entered_without_difficulty() {
        let line = r#"[18:13:06.139] [@Jerran Zeva#689501114780828|(4618.41,4698.29,706.02,-78.94)|(1/426912)] [] [] [AreaEntered {836045448953664}: Imperial Fleet {137438989504}] (he3000) <v7.0.0b>"#;

        let entry = parse_area_entered_line(line).expect("Should parse");
        assert_eq!(entry.area_name, "Imperial Fleet");
        assert_eq!(entry.area_id, 137438989504);
        assert_eq!(entry.difficulty_name, "");
        assert_eq!(entry.difficulty_id, 0);
        assert_eq!(entry.display_name(), "Imperial Fleet");
    }

    #[test]
    fn test_parse_german_localization() {
        let line = r#"[19:57:55.960] [@Calstone#690129162696566|(4659.45,4702.27,708.82,-41.55)|(1/416194)] [] [] [GebietBetreten {836045448953664}: Imperiale Flotte {137438989504}] (he4001) <v7.0.0b>"#;

        let entry = parse_area_entered_line(line).expect("Should parse");
        assert_eq!(entry.area_name, "Imperiale Flotte");
        assert_eq!(entry.area_id, 137438989504);
    }

    #[test]
    fn test_german_difficulty_uses_id() {
        let line = r#"[19:58:12.345] [@Kemrydas#690129162696566|(1.0,2.0,3.0,0.0)|(400000/400000)] [] [] [GebietBetreten {836045448953664}: Tal der Maschinengötter {137438993410} 8 Spieler, Meister {836045448953655}] (he4001) <v7.0.0b>"#;

        let entry = parse_area_entered_line(line).expect("Should parse");
        assert_eq!(entry.difficulty_id, 836045448953655);
        assert_eq!(entry.difficulty_tier(), Some("nim"));
        assert_eq!(entry.display_name(), "Tal der Maschinengötter NiM 8");
    }

    #[test]
    fn test_difficulty_tier() {
        let mut entry = FileAreaEntry {
            area_id: 1,
            area_name: "Dxun".to_string(),
            difficulty_id: baras_engine::game_data::difficulty_id::VETERAN_16,
            difficulty_name: String::new(),
        };
        assert_eq!(entry.difficulty_tier(), Some("hm"));

        entry.difficulty_id = baras_engine::game_data::difficulty_id::STORY_8;
        assert_eq!(entry.difficulty_tier(), Some("sm"));

        entry.difficulty_id = baras_engine::game_data::difficulty_id::MASTER_4;
        assert_eq!(entry.difficulty_tier(), Some("fp"));

        entry.difficulty_id = 0;
        assert_eq!(entry.difficulty_tier(), None);
    }

    #[test]
    fn test_display_name() {
        let nim_16 = FileAreaEntry {
            area_id: 1,
            area_name: "Dxun".to_string(),
            difficulty_id: 2,
            difficulty_name: "16 Player Master".to_string(),
        };
        assert_eq!(nim_16.display_name(), "Dxun NiM 16");

        let hm_8 = FileAreaEntry {
            area_id: 1,
            area_name: "The Ravagers".to_string(),
            difficulty_id: 2,
            difficulty_name: "8 Player Veteran".to_string(),
        };
        assert_eq!(hm_8.display_name(), "The Ravagers HM 8");

        let sm_16 = FileAreaEntry {
            area_id: 1,
            area_name: "Eternity Vault".to_string(),
            difficulty_id: 2,
            difficulty_name: "16 Player Story".to_string(),
        };
        assert_eq!(sm_16.display_name(), "Eternity Vault SM 16");

        let fp_4 = FileAreaEntry {
            area_id: 1,
            area_name: "Hammer Station".to_string(),
            difficulty_id: 2,
            difficulty_name: "4 Player Veteran".to_string(),
        };
        assert_eq!(fp_4.display_name(), "Hammer Station 4 Player Veteran");

        let without_diff = FileAreaEntry {
            area_id: 1,
            area_name: "Imperial Fleet".to_string(),
            difficulty_id: 0,
            difficulty_name: String::new(),
        };
        assert_eq!(without_diff.display_name(), "Imperial Fleet");
    }
}

#[cfg(test)]
mod scan_tests {
    use super::*;

    #[test]
    #[ignore]
    fn scan_timing_on_real_log() {
        let Ok(path) = std::env::var("AREA_SCAN_FILE") else {
            return;
        };
        let known: HashSet<i64> = baras_engine::game_data::pvp_area_ids().collect();
        let t = std::time::Instant::now();
        let areas = extract_areas_from_file(Path::new(&path), &known).unwrap();
        println!(
            "{:?} in {:?}",
            areas.iter().map(|a| a.area_name.as_str()).collect::<Vec<_>>(),
            t.elapsed()
        );
    }
}

#[cfg(test)]
#[path = "area_cache_tests.rs"]
mod cache_tests;
