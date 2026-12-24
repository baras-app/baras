use std::io;
use std::path::PathBuf;

use parquet::errors::ParquetError;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("could not create {}: {source}", .path.display())]
    Create { path: PathBuf, source: io::Error },
    #[error("could not write {}: {source}", .path.display())]
    Write { path: PathBuf, source: ParquetError },
}
