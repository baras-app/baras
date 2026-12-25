use std::io;
use std::path::PathBuf;

use baras_engine::SCHEMA_VERSION;
use parquet::errors::ParquetError;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("could not create {}: {source}", .path.display())]
    Create { path: PathBuf, source: io::Error },
    #[error("could not write {}: {source}", .path.display())]
    Write { path: PathBuf, source: ParquetError },
}

/// Why a file is not a pull's
#[derive(Debug, thiserror::Error)]
pub enum PullFileError {
    #[error("could not open {}: {source}", .path.display())]
    Open { path: PathBuf, source: io::Error },
    #[error("could not read {}: {source}", .path.display())]
    Read { path: PathBuf, source: ParquetError },
    /// `found` is None in a Parquet file that BARAS did not write
    #[error("{} has schema version {found:?}, this program reads {}", .path.display(), SCHEMA_VERSION)]
    OtherSchema { path: PathBuf, found: Option<u32> },
    #[error("the fight in {} cannot be read: {source}", .path.display())]
    Fight { path: PathBuf, source: serde_json::Error },
}
