use std::fs::File;
use std::path::Path;

use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;

use super::columns::encounter_schema;
use super::pull_rows::{LiveRows, PullRows};
use super::row_context::RowContext;
use super::{StorageError, encounter_filename};
use crate::engine::{Engine, Step};

/// Turns what the engine did into one table per pull
pub struct PullRecorder {
    rows: PullRows,
    next_file: u32,
}

/// The rows of a pull that is over
pub struct FinishedPull {
    /// How many pulls ended before it
    pub file: u32,
    pub batches: Vec<RecordBatch>,
}

impl PullRecorder {
    /// `next_file` pulls are over already. Rows are held in chunks of `chunk_rows`: small ones make `live` cheap,
    /// `usize::MAX` gives every pull a single batch.
    pub fn new(next_file: u32, chunk_rows: usize) -> Self {
        Self {
            rows: PullRows::new(chunk_rows),
            next_file,
        }
    }

    /// Right after the step, and for each of its `before` first. Returns the pull it ended.
    pub fn record(&mut self, engine: &Engine, step: &Step) -> Option<FinishedPull> {
        // A recorded line that ended a pull is the first of the next
        let finished = step.closed.and_then(|_| self.cut());
        if step.recorded
            && let Some(event) = &step.event
        {
            let row = RowContext::of(event, engine.cache(), self.next_file);
            self.rows.append(event, &row);
        }
        finished
    }

    pub fn live(&self) -> LiveRows<'_> {
        self.rows.live()
    }

    fn cut(&mut self) -> Option<FinishedPull> {
        let file = self.next_file;
        self.next_file += 1;
        let batches = self.rows.take();
        (!batches.is_empty()).then_some(FinishedPull { file, batches })
    }
}

impl FinishedPull {
    pub fn write(&self, dir: &Path) -> Result<(), StorageError> {
        write_parquet(&dir.join(encounter_filename(self.file)), &self.batches)
    }
}

fn write_parquet<'a>(path: &Path, batches: impl IntoIterator<Item = &'a RecordBatch>) -> Result<(), StorageError> {
    let file = File::create(path).map_err(|source| StorageError::Create {
        path: path.to_path_buf(),
        source,
    })?;
    let properties = WriterProperties::builder()
        .set_compression(Compression::LZ4_RAW)
        .build();
    let encode = || {
        let mut writer = ArrowWriter::try_new(file, encounter_schema(), Some(properties))?;
        for batch in batches {
            writer.write(batch)?;
        }
        writer.close()
    };
    encode().map(drop).map_err(|source| StorageError::Write {
        path: path.to_path_buf(),
        source,
    })
}
