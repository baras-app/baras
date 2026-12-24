use std::sync::atomic::{AtomicU64, Ordering};

use arrow::record_batch::RecordBatch;

use super::columns::Columns;
use baras_engine::{CombatEvent, EventContext};

/// Arrow counts the bytes of a text column in an i32, and every row repeats names from the log. A multiple of Parquet's
/// write batch (1,024), so where a long pull is split does not show in its file.
const MAX_CHUNK_ROWS: usize = 65_536;
/// Past this the builders grow on their own
const MAX_CAPACITY: usize = 50_000;

static NEXT_BUFFER_ID: AtomicU64 = AtomicU64::new(0);

fn next_buffer_id() -> u64 {
    NEXT_BUFFER_ID.fetch_add(1, Ordering::Relaxed)
}

/// The rows of the pull going on. Only the last chunk still changes.
pub(super) struct PullRows {
    sealed: Vec<RecordBatch>,
    open: Columns,
    chunk_rows: usize,
    buffer_id: u64,
}

/// The rows so far, for a query while the fight goes on
pub struct LiveRows<'a> {
    /// Another one means the rows started over
    pub buffer_id: u64,
    pub sealed: &'a [RecordBatch],
    /// A copy of the chunk still being filled
    pub open: Option<RecordBatch>,
}

impl PullRows {
    pub fn new(chunk_rows: Option<usize>) -> Self {
        let chunk_rows = chunk_rows.map_or(MAX_CHUNK_ROWS, |rows| rows.min(MAX_CHUNK_ROWS));
        Self {
            sealed: Vec::new(),
            open: Columns::with_capacity(chunk_rows.min(MAX_CAPACITY)),
            chunk_rows,
            buffer_id: next_buffer_id(),
        }
    }

    pub fn append(&mut self, event: &CombatEvent, encounter_idx: u32, context: &EventContext<'_>) {
        self.open.append(event, encounter_idx, context);
        if self.open.len() >= self.chunk_rows {
            self.seal();
        }
    }

    /// Hands out all rows and starts over
    pub fn take(&mut self) -> Vec<RecordBatch> {
        self.seal();
        self.buffer_id = next_buffer_id();
        std::mem::take(&mut self.sealed)
    }

    pub fn live(&self) -> LiveRows<'_> {
        let open = (self.open.len() > 0).then(|| self.open.batch());
        LiveRows {
            buffer_id: self.buffer_id,
            sealed: &self.sealed,
            open: open.and_then(|batch| batch.inspect_err(log_mismatch).ok()),
        }
    }

    fn seal(&mut self) {
        if self.open.len() > 0
            && let Ok(batch) = self.open.take_batch().inspect_err(log_mismatch)
        {
            self.sealed.push(batch);
        }
    }
}

/// Only a column that does not fit the schema gets here, which the test below rules out
fn log_mismatch(error: &arrow::error::ArrowError) {
    tracing::error!(%error, "Combat rows do not fit their schema");
}

#[cfg(test)]
mod tests {
    use arrow::array::{Array, Float32Array};

    use super::*;
    use crate::storage::columns::encounter_schema;
    use baras_engine::encounter::ShieldCredit;
    use baras_engine::log::Entity;
    use baras_types::Position;

    #[test]
    fn rows_fit_the_schema_and_a_live_copy_equals_the_sealed_chunk() {
        let credits = [ShieldCredit {
            effect_id: 1,
            source_id: 2,
            amount: 300,
        }];
        let event = |position| CombatEvent {
            line_number: 1,
            timestamp: chrono::NaiveDateTime::default(),
            source_entity: Entity {
                position,
                ..Default::default()
            },
            target_entity: Entity::default(),
            action: Default::default(),
            effect: Default::default(),
            details: Default::default(),
        };
        let context = |shield_credits| EventContext {
            combat_time_secs: None,
            phase_id: None,
            phase_name: None,
            area_name: "",
            boss_name: None,
            difficulty: None,
            target_is_boss: false,
            shield_credits,
        };
        let position = Position {
            x: 137.28,
            y: -120.98,
            z: -8.85,
            facing: 81.28,
        };

        let mut rows = PullRows::new(Some(2));
        rows.append(&event(Some(position)), 0, &context(&credits));
        rows.append(&event(None), 0, &context(&[]));
        rows.append(&event(None), 0, &context(&credits));
        assert_eq!((rows.sealed.len(), rows.open.len()), (1, 1));
        let open = rows.live().open.expect("the third row");
        let batches = rows.take();
        assert_eq!(batches[1], open);
        assert!(rows.live().sealed.is_empty() && rows.live().open.is_none());

        let first = &batches[0];
        assert_eq!(first.schema(), encounter_schema());
        let x = first.column_by_name("source_x").unwrap();
        let x = x.as_any().downcast_ref::<Float32Array>().unwrap();
        assert_eq!(x.value(0), 137.28);
        assert!(x.is_null(1));
        assert!(first.column_by_name("shield_credits").unwrap().is_null(1));
    }
}
