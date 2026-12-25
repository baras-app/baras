mod columns;
mod error;
mod pull_file;
mod pull_rows;
mod recorder;
mod shield_column;

pub use error::{PullFileError, StorageError};
pub use pull_file::PullFile;
pub use pull_rows::LiveRows;
pub use recorder::{FinishedPull, PullRecorder};

pub fn encounter_filename(encounter_idx: u32) -> String {
    format!("{:04}.parquet", encounter_idx)
}
