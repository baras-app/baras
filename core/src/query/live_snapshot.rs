use datafusion::arrow::record_batch::RecordBatch;

use crate::storage::LiveRows;

/// The rows of the fight going on, on their own: the recorder goes on while a query waits its turn. The sealed chunks
/// are shared, not copied.
pub struct LiveSnapshot {
    pub(super) buffer_id: u64,
    pub(super) batches: Vec<RecordBatch>,
}

impl From<LiveRows<'_>> for LiveSnapshot {
    fn from(rows: LiveRows<'_>) -> Self {
        Self {
            buffer_id: rows.buffer_id,
            batches: rows.sealed.iter().cloned().chain(rows.open).collect(),
        }
    }
}
