use std::fs::File;
use std::path::Path;

use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::errors::ParquetError;
use parquet::file::properties::WriterProperties;

use super::columns::encounter_schema;
use super::pull_file::metadata_of;
use super::pull_rows::{LiveRows, PullRows};
use super::{StorageError, encounter_filename};
use baras_engine::encounter::summary::FinishedFight;
use baras_engine::{Engine, Step};

/// Turns what the engine did into one table per pull
pub struct PullRecorder {
    rows: PullRows,
    next_file: u32,
}

/// A pull that is over: nothing changes it anymore
pub struct FinishedPull {
    /// How many pulls ended before it
    pub file: u32,
    pub batches: Vec<RecordBatch>,
    /// None for one that was no real fight
    pub fight: Option<FinishedFight>,
    /// `Engine::definitions_hash` as it ended
    pub definitions_hash: Option<String>,
}

impl PullRecorder {
    /// `next_file` pulls are over already. Rows are held in chunks of `chunk_rows`, at most and by default 65,536: small
    /// ones make `live` cheap.
    pub fn new(next_file: u32, chunk_rows: Option<usize>) -> Self {
        Self {
            rows: PullRows::new(chunk_rows),
            next_file,
        }
    }

    /// Right after the step, and for each of its `before` first. Returns the pull it ended.
    pub fn record(&mut self, engine: &Engine, step: &Step) -> Option<FinishedPull> {
        // A recorded line that ended a pull is the first of the next
        let finished = step.closed.and_then(|closed| self.cut(engine, closed.encounter_id));
        if step.recorded
            && let Some(event) = &step.event
        {
            self.rows.append(event, self.next_file, &engine.event_context(event));
        }
        finished
    }

    pub fn live(&self) -> LiveRows<'_> {
        self.rows.live()
    }

    fn cut(&mut self, engine: &Engine, encounter_id: u64) -> Option<FinishedPull> {
        let file = self.next_file;
        self.next_file += 1;
        let batches = self.rows.take();
        (!batches.is_empty()).then(|| FinishedPull {
            file,
            batches,
            fight: engine.finished_fight(encounter_id).cloned(),
            definitions_hash: engine.definitions_hash().map(str::to_string),
        })
    }
}

impl FinishedPull {
    /// One file with the rows and, in its metadata, the fight and what it was read with
    pub fn write(&self, dir: &Path) -> Result<(), StorageError> {
        let path = dir.join(encounter_filename(self.file));
        let file = match File::create(&path) {
            Ok(file) => file,
            Err(source) => return Err(StorageError::Create { path, source }),
        };
        self.encode(file).map_err(|source| StorageError::Write { path, source })
    }

    fn encode(&self, file: File) -> Result<(), ParquetError> {
        let properties = WriterProperties::builder()
            .set_compression(Compression::LZ4_RAW)
            .set_key_value_metadata(Some(metadata_of(self)?))
            .build();
        let mut writer = ArrowWriter::try_new(file, encounter_schema(), Some(properties))?;
        for batch in &self.batches {
            writer.write(batch)?;
        }
        writer.close().map(drop)
    }
}
