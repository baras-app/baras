mod columns;
mod error;
mod fight_file;
mod recorder;
mod row_chunks;
mod shield_column;

pub use error::{FightFileError, StorageError};
pub use fight_file::FightFile;
pub use recorder::{FightRecorder, FightRows};
pub use row_chunks::LiveRows;

pub fn fight_filename(fight_id: u32) -> String {
    format!("{:04}.parquet", fight_id)
}
