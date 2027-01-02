use std::fs::File;
use std::path::{Path, PathBuf};

use baras_engine::fight::summary::FinishedFight;
use baras_engine::{RULES_VERSION, SCHEMA_VERSION, VERSION};
use parquet::errors::ParquetError;
use parquet::file::metadata::KeyValue;
use parquet::file::reader::{FileReader, SerializedFileReader};

use super::{FightFileError, FightRows};

const SCHEMA_KEY: &str = "schema_version";
const FIGHT_KEY: &str = "fight";

/// The Parquet file of a fight, which has everything about it: its rows, for `QueryContext::register_parquet`, and its
/// fight
pub struct FightFile {
    pub path: PathBuf,
    /// None for one that was no real fight
    pub fight: Option<FinishedFight>,
}

impl FightFile {
    /// Reads the metadata alone, not the rows
    pub fn open(path: &Path) -> Result<Self, FightFileError> {
        let path = path.to_path_buf();
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(source) => return Err(FightFileError::Open { path, source }),
        };
        let reader = match SerializedFileReader::new(file) {
            Ok(reader) => reader,
            Err(source) => return Err(FightFileError::Read { path, source }),
        };
        let metadata = reader.metadata().file_metadata().key_value_metadata();
        let found = value(metadata, SCHEMA_KEY).and_then(|version| version.parse().ok());
        if found != Some(SCHEMA_VERSION) {
            return Err(FightFileError::OtherSchema { path, found });
        }
        match value(metadata, FIGHT_KEY).map(serde_json::from_str).transpose() {
            Ok(fight) => Ok(Self { path, fight }),
            Err(source) => Err(FightFileError::Fight { path, source }),
        }
    }
}

fn value<'a>(metadata: Option<&'a Vec<KeyValue>>, key: &str) -> Option<&'a str> {
    let entry = metadata?.iter().find(|entry| entry.key == key)?;
    entry.value.as_deref()
}

/// docs/format.md describes it
pub(super) fn metadata_of(rows: &FightRows) -> Result<Vec<KeyValue>, ParquetError> {
    let entry = |key: &str, value: String| KeyValue::new(key.to_string(), value);
    let mut metadata = vec![
        entry(SCHEMA_KEY, SCHEMA_VERSION.to_string()),
        entry("rules_version", RULES_VERSION.to_string()),
        entry("engine_version", VERSION.to_string()),
    ];
    if let Some(hash) = &rows.definitions_hash {
        metadata.push(entry("definitions_hash", hash.clone()));
    }
    if let Some(fight) = &rows.fight {
        let json = serde_json::to_string(fight).map_err(|e| ParquetError::External(Box::new(e)))?;
        metadata.push(entry(FIGHT_KEY, json));
    }
    Ok(metadata)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::fight_filename;

    #[test]
    fn a_file_gives_back_its_fight() {
        let folder = tempfile::tempdir().unwrap();
        let rows = FightRows {
            file: 7,
            batches: Vec::new(),
            fight: Some(FinishedFight {
                fight_id: 7,
                name: "Götter der Maschine - 2".into(),
                duration_ms: 1_234,
                ..Default::default()
            }),
            definitions_hash: Some("5f0c".into()),
        };
        rows.write(folder.path()).unwrap();
        let path = folder.path().join(fight_filename(7));
        let read = FightFile::open(&path).unwrap().fight;
        assert_eq!(
            serde_json::to_value(read).unwrap(),
            serde_json::to_value(rows.fight).unwrap()
        );
    }
}
