use std::io;
use std::path::PathBuf;

use baras_engine::{SCHEMA_VERSION, shown};
use parquet::errors::ParquetError;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("could not write {}: {source}", shown(.path))]
    Write { path: PathBuf, source: ParquetError },
}

/// Why a file is not a fight's
#[derive(Debug, thiserror::Error)]
pub enum FightFileError {
    #[error("could not open {}: {source}", shown(.path))]
    Open { path: PathBuf, source: io::Error },
    #[error("could not read {}: {source}", shown(.path))]
    Read { path: PathBuf, source: ParquetError },
    /// `found` is None in a Parquet file that BARAS did not write
    #[error("{} has schema version {found:?}, this program reads {}", shown(.path), SCHEMA_VERSION)]
    OtherSchema { path: PathBuf, found: Option<u32> },
    #[error("the fight in {} cannot be read: {source}", shown(.path))]
    Fight { path: PathBuf, source: serde_json::Error },
}
