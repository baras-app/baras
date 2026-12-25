use std::fs::File;
use std::path::Path;

use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::errors::ParquetError;
use parquet::file::properties::WriterProperties;

use super::columns::encounter_schema;
use super::fight_file::metadata_of;
use super::row_chunks::{LiveRows, RowChunks};
use super::{StorageError, fight_filename};
use baras_engine::atomic_write::write_atomic_with;
use baras_engine::fight::summary::FinishedFight;
use baras_engine::{Engine, Step};

/// Turns what the engine did into one table per fight
pub struct FightRecorder {
    rows: RowChunks,
    next_file: u32,
}

/// A fight that is over: nothing changes it anymore
pub struct FightRows {
    /// How many fights ended before it
    pub file: u32,
    pub batches: Vec<RecordBatch>,
    /// None for one that was no real fight
    pub fight: Option<FinishedFight>,
    /// `Engine::definitions_hash` as it ended
    pub definitions_hash: Option<String>,
}

impl FightRecorder {
    /// `next_file` fights are over already. Rows are held in chunks of `chunk_rows`, at most and by default 65,536: small
    /// ones make `live` cheap.
    pub fn new(next_file: u32, chunk_rows: Option<usize>) -> Self {
        Self {
            rows: RowChunks::new(chunk_rows),
            next_file,
        }
    }

    /// Right after the step, and for each of its `before` first. Returns the fight it ended.
    pub fn record(&mut self, engine: &Engine, step: &Step) -> Option<FightRows> {
        // A recorded line that ended a fight is the first of the next
        let finished = step.closed.and_then(|closed| self.cut(engine, closed.fight_id));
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

    fn cut(&mut self, engine: &Engine, fight_id: u64) -> Option<FightRows> {
        let file = self.next_file;
        self.next_file += 1;
        let batches = self.rows.take();
        (!batches.is_empty()).then(|| FightRows {
            file,
            batches,
            fight: engine.finished_fight(fight_id).cloned(),
            definitions_hash: engine.definitions_hash().map(str::to_string),
        })
    }
}

impl FightRows {
    /// One file with the rows and, in its metadata, the fight and what it was read with. It is there whole or not at all
    pub fn write(&self, dir: &Path) -> Result<(), StorageError> {
        let path = dir.join(fight_filename(self.file));
        write_atomic_with(&path, |file| self.encode(file)).map_err(|source| StorageError::Write { path, source })
    }

    fn encode(&self, file: &File) -> Result<(), ParquetError> {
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
